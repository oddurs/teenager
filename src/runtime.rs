use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use serde::Serialize;

use crate::ast::{
    AssignOp, AssignTarget, BinaryOp, Expr, ExprKind, Program, Stmt, StmtKind, UnaryOp,
};
use crate::error::TeenagerError;
use crate::parser::parse_program;
use crate::span::Span;
use crate::value::{
    BacktalkEntry, Binding, CacheAtom, CellState, ChoreKind, ChoreState, Env, EnvFrame,
    FloorRecord, LazyCell, Mood, UserChore, Value,
};

const INITIAL_PATIENCE: i32 = 85;
const MAX_PATIENCE: i32 = 100;
const MAX_CALL_DEPTH: usize = 96;
const MAX_LOOP_TURNS: usize = 5_000;

const EXCUSES: &[&str] = &[
    "my phone was at 2%",
    "the wifi in my room is literally unusable",
    "nobody told me it was due today",
    "i was literally JUST about to do it",
    "my charger doesn't reach the desk",
    "mercury is in retrograde or whatever",
    "i got distracted cleaning out my camera roll",
    "you didn't say please",
    "that sounds like a tomorrow problem",
    "my group partner ghosted the shared doc",
    "i have a massive headache from fifth period",
    "i thought that part was extra credit",
];

const BUILTINS: &[&str] = &[
    "floor", "mood", "patience", "len", "shove", "yank", "keys", "text", "num", "type_of", "abs",
    "min", "max", "round",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct RunConfig {
    pub grounded: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunReport {
    pub stdout: Vec<String>,
    pub backtalk: Vec<BacktalkEntry>,
    pub floor: Vec<FloorRecord>,
    pub mood: Mood,
    pub patience: i32,
    pub chores_completed: usize,
    pub chores_ghosted: usize,
    pub repeat_answers: usize,
    pub screen_time_mins: i32,
    pub last_value: Option<String>,
}

enum Signal {
    None,
    Here(Value),
    Bail(Value),
    Ragequit(Span),
    ZoneOut(Span),
}

struct DeferredBlock {
    chore_id: usize,
    env: Env,
    body: Vec<Stmt>,
}

#[derive(Default)]
struct CurfewFrame {
    later: Vec<DeferredBlock>,
    someday: Vec<DeferredBlock>,
}

pub struct Interpreter {
    config: RunConfig,
    root_env: Env,
    patience: i32,
    step: usize,
    chores_forced_count: usize,
    next_chore_id: usize,
    next_fn_id: usize,
    call_depth: usize,
    side_effect_epoch: usize,
    stdout: Vec<String>,
    backtalk: Vec<BacktalkEntry>,
    floor: Vec<FloorRecord>,
    curfew_stack: Vec<CurfewFrame>,
    memo_cache: HashMap<(usize, Vec<CacheAtom>), Value>,
    memo_snark_counts: HashMap<usize, usize>,
    repeat_answers: usize,
    last_bribe: Option<String>,
    screen_time_mins: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct InspectOutcome {
    pub ok: bool,
    pub report: RunReport,
    pub diagnostic: Option<String>,
}

pub fn run_source(source: &str, config: RunConfig) -> Result<RunReport, TeenagerError> {
    let program = parse_program(source)?;
    let mut interp = Interpreter::new(config);
    interp.eval_program(&program)?;
    Ok(interp.finish_report(None))
}

pub fn inspect_source(source_name: &str, source: &str, config: RunConfig) -> InspectOutcome {
    let mut interp = Interpreter::new(config);
    let program = match parse_program(source) {
        Ok(prog) => prog,
        Err(err) => {
            return InspectOutcome {
                ok: false,
                report: interp.snapshot_report(),
                diagnostic: Some(err.format_diagnostic(source_name, source)),
            };
        }
    };

    match interp.eval_program(&program) {
        Ok(()) => InspectOutcome {
            ok: true,
            report: interp.finish_report(None),
            diagnostic: None,
        },
        Err(err) => InspectOutcome {
            ok: false,
            report: interp.snapshot_report(),
            diagnostic: Some(err.format_diagnostic(source_name, source)),
        },
    }
}

impl Interpreter {
    pub fn new(config: RunConfig) -> Self {
        let root_env = EnvFrame::root();
        {
            let mut frame = root_env.borrow_mut();
            for &name in BUILTINS {
                frame.bindings.insert(
                    name.to_string(),
                    Binding {
                        mutable: false,
                        cell: Rc::new(RefCell::new(CellState::Ready(Value::Builtin(name)))),
                    },
                );
            }
        }

        Self {
            config,
            root_env,
            patience: INITIAL_PATIENCE,
            step: 0,
            chores_forced_count: 0,
            next_chore_id: 1,
            next_fn_id: 1,
            call_depth: 0,
            side_effect_epoch: 0,
            stdout: Vec::new(),
            backtalk: Vec::new(),
            floor: Vec::new(),
            curfew_stack: vec![CurfewFrame::default()],
            memo_cache: HashMap::new(),
            memo_snark_counts: HashMap::new(),
            repeat_answers: 0,
            last_bribe: None,
            screen_time_mins: 0,
        }
    }

    /// Runs a snippet in the persistent root environment (used by the interactive REPL)
    /// and returns the newly produced report snapshot for this turn.
    pub fn eval_repl_line(&mut self, source: &str) -> Result<RunReport, TeenagerError> {
        let start_out = self.stdout.len();
        let start_talk = self.backtalk.len();
        let program = parse_program(source)?;
        let env = Rc::clone(&self.root_env);
        let mut last_val = None;

        for (idx, stmt) in program.stmts.iter().enumerate() {
            let is_last = idx + 1 == program.stmts.len();
            if is_last && let StmtKind::Expr(expr) = &stmt.kind {
                let v = self.eval_expr(expr, &env)?;
                let forced = self.force_value(v, expr.span)?;
                if !matches!(forced, Value::Ghosted) {
                    last_val = Some(forced.to_string());
                }
                continue;
            }
            let sig = self.exec_stmt(stmt, &env)?;
            self.reject_stray_signal(sig, stmt.span)?;
        }

        self.flush_top_curfew(false)?;

        let completed = self
            .floor
            .iter()
            .filter(|r| matches!(r.state, ChoreState::Forced | ChoreState::CrammedAtCurfew))
            .count();
        let ghosted = self
            .floor
            .iter()
            .filter(|r| matches!(r.state, ChoreState::OnTheFloor | ChoreState::Ghosted))
            .count();

        Ok(RunReport {
            stdout: self.stdout[start_out..].to_vec(),
            backtalk: self.backtalk[start_talk..].to_vec(),
            floor: self.floor.clone(),
            mood: self.mood(),
            patience: self.patience,
            chores_completed: completed,
            chores_ghosted: ghosted,
            repeat_answers: self.repeat_answers,
            screen_time_mins: self.screen_time_mins,
            last_value: last_val,
        })
    }

    pub fn snapshot_report(&self) -> RunReport {
        let completed = self
            .floor
            .iter()
            .filter(|r| matches!(r.state, ChoreState::Forced | ChoreState::CrammedAtCurfew))
            .count();
        let ghosted = self
            .floor
            .iter()
            .filter(|r| matches!(r.state, ChoreState::OnTheFloor | ChoreState::Ghosted))
            .count();

        RunReport {
            stdout: self.stdout.clone(),
            backtalk: self.backtalk.clone(),
            floor: self.floor.clone(),
            mood: self.mood(),
            patience: self.patience,
            chores_completed: completed,
            chores_ghosted: ghosted,
            repeat_answers: self.repeat_answers,
            screen_time_mins: self.screen_time_mins,
            last_value: None,
        }
    }

    pub fn mood(&self) -> Mood {
        Mood::from_patience(self.patience)
    }

    fn eval_program(&mut self, program: &Program) -> Result<(), TeenagerError> {
        if self.config.grounded {
            self.backtalk(
                "grounded mode active — doing every chore immediately under protest".to_string(),
            );
        }
        let env = Rc::clone(&self.root_env);
        let sig = self.exec_block(&program.stmts, &env)?;
        if let Some(first) = program.stmts.first() {
            self.reject_stray_signal(sig, first.span)?;
        }
        self.flush_top_curfew(true)?;
        Ok(())
    }

    fn reject_stray_signal(&self, sig: Signal, fallback_span: Span) -> Result<(), TeenagerError> {
        match sig {
            Signal::None => Ok(()),
            Signal::Here(_) | Signal::Bail(_) => Err(TeenagerError::Runtime {
                span: fallback_span,
                message: "`here` or `bail` used outside a `chore`".to_string(),
                snark: "you didn't even assign me a chore to quit from.".to_string(),
            }),
            Signal::Ragequit(span) => Err(TeenagerError::Runtime {
                span,
                message: "`ragequit` used outside a loop".to_string(),
                snark: "there's no loop to storm out of right now.".to_string(),
            }),
            Signal::ZoneOut(span) => Err(TeenagerError::Runtime {
                span,
                message: "`zone_out` used outside a loop".to_string(),
                snark: "save spacing out for an actual `drag` or `nag_until` loop.".to_string(),
            }),
        }
    }

    fn finish_report(mut self, last_value: Option<String>) -> RunReport {
        let mut skipped_names = Vec::new();
        for rec in &mut self.floor {
            if rec.state == ChoreState::OnTheFloor {
                rec.state = ChoreState::Ghosted;
                skipped_names.push(rec.label.clone());
            } else if rec.state == ChoreState::Ghosted {
                skipped_names.push(rec.label.clone());
            }
        }

        let completed = self
            .floor
            .iter()
            .filter(|r| matches!(r.state, ChoreState::Forced | ChoreState::CrammedAtCurfew))
            .count();
        let ghosted = skipped_names.len();

        let summary = if ghosted > 0 {
            let preview = if skipped_names.len() <= 4 {
                skipped_names.join(", ")
            } else {
                format!(
                    "{}, +{} more",
                    skipped_names[..4].join(", "),
                    skipped_names.len() - 4
                )
            };
            format!(
                "curfew hit: finished {completed} chore(s), got away with skipping {ghosted} ({preview})"
            )
        } else if completed > 0 {
            format!(
                "curfew hit: you actually made me do all {completed} chore(s). zero trust in this house."
            )
        } else {
            "curfew hit: did literally zero chores today. 10/10.".to_string()
        };
        self.backtalk(summary);

        RunReport {
            stdout: self.stdout,
            backtalk: self.backtalk,
            floor: self.floor,
            mood: Mood::from_patience(self.patience),
            patience: self.patience,
            chores_completed: completed,
            chores_ghosted: ghosted,
            repeat_answers: self.repeat_answers,
            screen_time_mins: self.screen_time_mins,
            last_value,
        }
    }

    fn backtalk(&mut self, message: String) {
        self.step += 1;
        self.backtalk.push(BacktalkEntry {
            step: self.step,
            mood: self.mood(),
            patience: self.patience,
            message,
        });
    }

    fn drain_patience(
        &mut self,
        amount: i32,
        span: Span,
        reason: Option<String>,
    ) -> Result<(), TeenagerError> {
        let before = self.mood();
        self.patience = (self.patience - amount).clamp(0, MAX_PATIENCE);
        let after = self.mood();

        if let Some(msg) = reason {
            self.backtalk(msg);
        } else if before != after && after != Mood::LockedDoor {
            let shift = match after {
                Mood::EyeRolling => "*rolls eyes* you're asking for a lot right now",
                Mood::Salty => "starting to get seriously salty tbh",
                Mood::FullMeltdown => "one more demand and i swear i'm locking my door",
                Mood::Unbothered | Mood::LockedDoor => "whatever",
            };
            self.backtalk(shift.to_string());
        }

        if self.patience == 0 {
            self.backtalk("*SLAMS DOOR* i'm done listening.".to_string());
            return Err(TeenagerError::DoorSlammed {
                span,
                chores_forced: self.chores_forced_count,
                snark: "OH MY GOD LEAVE ME ALONE. my patience hit 0/100.".to_string(),
            });
        }
        Ok(())
    }

    fn restore_patience(&mut self, gain: i32, note: String) {
        self.patience = (self.patience + gain).clamp(0, MAX_PATIENCE);
        self.backtalk(note);
    }

    fn register_chore(&mut self, label: String, kind: ChoreKind, line: usize) -> (usize, String) {
        let id = self.next_chore_id;
        self.next_chore_id += 1;
        let hash: usize = label.bytes().map(usize::from).sum();
        let excuse = EXCUSES[(id + hash) % EXCUSES.len()].to_string();
        self.floor.push(FloorRecord {
            id,
            label,
            kind,
            line,
            excuse: excuse.clone(),
            state: ChoreState::OnTheFloor,
        });
        (id, excuse)
    }

    fn set_chore_state(&mut self, id: usize, state: ChoreState) {
        if let Some(rec) = self.floor.iter_mut().find(|r| r.id == id) {
            rec.state = state;
        }
    }

    fn exec_block(&mut self, stmts: &[Stmt], env: &Env) -> Result<Signal, TeenagerError> {
        for stmt in stmts {
            let sig = self.exec_stmt(stmt, env)?;
            if !matches!(sig, Signal::None) {
                return Ok(sig);
            }
        }
        Ok(Signal::None)
    }

    fn exec_stmt(&mut self, stmt: &Stmt, env: &Env) -> Result<Signal, TeenagerError> {
        match &stmt.kind {
            StmtKind::Bind {
                mutable,
                name,
                value,
            } => {
                self.exec_bind(*mutable, name, value, stmt.span, env)?;
                Ok(Signal::None)
            }
            StmtKind::Assign { target, op, value } => {
                self.exec_assign(target, *op, value, stmt.span, env)?;
                Ok(Signal::None)
            }
            StmtKind::ChoreDef { name, params, body } => {
                let fn_id = self.next_fn_id;
                self.next_fn_id += 1;
                let chore = Value::Chore(Rc::new(UserChore {
                    id: fn_id,
                    name: name.clone(),
                    params: params.clone(),
                    body: body.clone(),
                    env: Rc::clone(env),
                }));
                env.borrow_mut().bindings.insert(
                    name.clone(),
                    Binding {
                        mutable: false,
                        cell: Rc::new(RefCell::new(CellState::Ready(chore))),
                    },
                );
                Ok(Signal::None)
            }
            StmtKind::Say { polite, loud, expr } => {
                let cost = if *polite { 1 } else { 2 };
                self.drain_patience(cost, stmt.span, None)?;
                let val = self.eval_expr(expr, env)?;
                let forced = self.force_value(val, expr.span)?;
                let text = if *loud {
                    format!("{}!!", forced.to_string().to_uppercase())
                } else {
                    forced.to_string()
                };
                self.side_effect_epoch += 1;
                self.stdout.push(text);
                Ok(Signal::None)
            }
            StmtKind::Here(opt_expr) => {
                let val = match opt_expr {
                    Some(e) => {
                        let raw = self.eval_expr(e, env)?;
                        self.force_value(raw, e.span)?
                    }
                    None => Value::Ghosted,
                };
                Ok(Signal::Here(val))
            }
            StmtKind::Bail(opt_expr) => {
                let val = match opt_expr {
                    Some(e) => {
                        let raw = self.eval_expr(e, env)?;
                        self.force_value(raw, e.span)?
                    }
                    None => Value::Ghosted,
                };
                self.backtalk("bailing out of chore early — not my problem anymore".to_string());
                Ok(Signal::Bail(val))
            }
            StmtKind::Cram { polite } => {
                let cost = if *polite { 2 } else { 6 };
                self.drain_patience(
                    cost,
                    stmt.span,
                    Some(if *polite {
                        "since you said please, cramming pending chores right now".to_string()
                    } else {
                        "UGH FINE, cramming everything right now".to_string()
                    }),
                )?;
                self.cram_current_scope(env, stmt.span)?;
                Ok(Signal::None)
            }
            StmtKind::Later { body } => {
                self.side_effect_epoch += 1;
                let label = format!("later block (line {})", stmt.span.line);
                let (chore_id, excuse) =
                    self.register_chore(label, ChoreKind::LaterBlock, stmt.span.line);
                self.backtalk(format!(
                    "shoved `later` block (line {}) under the bed — \"{excuse}\"",
                    stmt.span.line
                ));
                if let Some(frame) = self.curfew_stack.last_mut() {
                    frame.later.push(DeferredBlock {
                        chore_id,
                        env: Rc::clone(env),
                        body: body.clone(),
                    });
                }
                Ok(Signal::None)
            }
            StmtKind::Someday { body } => {
                self.side_effect_epoch += 1;
                let label = format!("someday block (line {})", stmt.span.line);
                let (chore_id, excuse) =
                    self.register_chore(label, ChoreKind::SomedayBlock, stmt.span.line);
                self.backtalk(format!(
                    "added `someday` block (line {}) to the maybe pile — \"{excuse}\"",
                    stmt.span.line
                ));
                if let Some(frame) = self.curfew_stack.last_mut() {
                    frame.someday.push(DeferredBlock {
                        chore_id,
                        env: Rc::clone(env),
                        body: body.clone(),
                    });
                }
                Ok(Signal::None)
            }
            StmtKind::Bribe(expr) => {
                self.exec_bribe(expr, stmt.span, env)?;
                Ok(Signal::None)
            }
            StmtKind::Scroll(expr) => {
                self.exec_scroll(expr, stmt.span, env)?;
                Ok(Signal::None)
            }
            StmtKind::Whatever => {
                self.backtalk("*shrugs* whatever.".to_string());
                Ok(Signal::None)
            }
            StmtKind::If { branches, fallback } => {
                for (cond, body) in branches {
                    let raw = self.eval_expr(cond, env)?;
                    let val = self.force_value(raw, cond.span)?;
                    if val.is_truthy() {
                        let child = EnvFrame::child(env);
                        return self.exec_block(body, &child);
                    }
                }
                if let Some(body) = fallback {
                    let child = EnvFrame::child(env);
                    return self.exec_block(body, &child);
                }
                Ok(Signal::None)
            }
            StmtKind::Drag { var, iter, body } => {
                let raw_iter = self.eval_expr(iter, env)?;
                let forced_iter = self.force_value(raw_iter, iter.span)?;
                let items = match forced_iter {
                    Value::List(list) => list.borrow().clone(),
                    Value::Text(s) => s.chars().map(|c| Value::Text(c.to_string())).collect(),
                    other => {
                        return Err(TeenagerError::Runtime {
                            span: iter.span,
                            message: format!(
                                "can't `drag` over a {} (`{other}`)",
                                other.type_name()
                            ),
                            snark: "give me a list, a `1..10` range, or text.".to_string(),
                        });
                    }
                };

                for (turn, item) in items.into_iter().enumerate() {
                    if turn >= MAX_LOOP_TURNS {
                        return Err(TeenagerError::Runtime {
                            span: stmt.span,
                            message: format!("loop dragged on past {MAX_LOOP_TURNS} turns"),
                            snark: "this is literally endless labor, i quit.".to_string(),
                        });
                    }
                    if turn >= 5 {
                        self.drain_patience(1, stmt.span, None)?;
                    }
                    let loop_env = EnvFrame::child(env);
                    loop_env.borrow_mut().bindings.insert(
                        var.clone(),
                        Binding {
                            mutable: true,
                            cell: Rc::new(RefCell::new(CellState::Ready(item))),
                        },
                    );
                    match self.exec_block(body, &loop_env)? {
                        Signal::None | Signal::ZoneOut(_) => {}
                        Signal::Ragequit(_) => {
                            self.backtalk(
                                "ragequit the loop. couldn't take another turn.".to_string(),
                            );
                            break;
                        }
                        other @ (Signal::Here(_) | Signal::Bail(_)) => return Ok(other),
                    }
                }
                Ok(Signal::None)
            }
            StmtKind::NagUntil { cond, body } => {
                let mut turns = 0usize;
                loop {
                    let raw_cond = self.eval_expr(cond, env)?;
                    let cond_val = self.force_value(raw_cond, cond.span)?;
                    if cond_val.is_truthy() {
                        break;
                    }
                    if turns >= MAX_LOOP_TURNS {
                        return Err(TeenagerError::Runtime {
                            span: stmt.span,
                            message: format!(
                                "`nag_until` never became `fr` after {MAX_LOOP_TURNS} turns"
                            ),
                            snark: "you're nagging me forever about something impossible."
                                .to_string(),
                        });
                    }
                    if turns >= 5 {
                        self.drain_patience(1, stmt.span, None)?;
                    }
                    turns += 1;
                    let loop_env = EnvFrame::child(env);
                    match self.exec_block(body, &loop_env)? {
                        Signal::None | Signal::ZoneOut(_) => {}
                        Signal::Ragequit(_) => {
                            self.backtalk("ragequit `nag_until` early.".to_string());
                            break;
                        }
                        other @ (Signal::Here(_) | Signal::Bail(_)) => return Ok(other),
                    }
                }
                Ok(Signal::None)
            }
            StmtKind::Ragequit => Ok(Signal::Ragequit(stmt.span)),
            StmtKind::ZoneOut => Ok(Signal::ZoneOut(stmt.span)),
            StmtKind::TryMe {
                try_body,
                blame_var,
                blame_body,
            } => {
                let try_env = EnvFrame::child(env);
                match self.exec_block(try_body, &try_env) {
                    Ok(sig) => Ok(sig),
                    Err(err) => {
                        let excuse_text = match &err {
                            TeenagerError::Drama { excuse, .. } => excuse.clone(),
                            TeenagerError::DoorSlammed { snark, .. } => {
                                // Recover barely enough patience to complain in the blame block.
                                self.patience = 12;
                                snark.clone()
                            }
                            TeenagerError::Runtime { message, .. } => message.clone(),
                            TeenagerError::BoomerSyntax { .. } | TeenagerError::Syntax { .. } => {
                                return Err(err);
                            }
                        };
                        self.backtalk(format!("blaming someone else for: \"{excuse_text}\""));
                        let blame_env = EnvFrame::child(env);
                        blame_env.borrow_mut().bindings.insert(
                            blame_var.clone(),
                            Binding {
                                mutable: false,
                                cell: Rc::new(RefCell::new(CellState::Ready(Value::Text(
                                    excuse_text,
                                )))),
                            },
                        );
                        self.exec_block(blame_body, &blame_env)
                    }
                }
            }
            StmtKind::Dramatic(expr) => {
                let raw = self.eval_expr(expr, env)?;
                let val = self.force_value(raw, expr.span)?;
                let excuse = val.to_string();
                self.backtalk(format!("starting drama: \"{excuse}\""));
                Err(TeenagerError::Drama {
                    span: stmt.span,
                    excuse,
                })
            }
            StmtKind::Expr(expr) => {
                let val = self.eval_expr(expr, env)?;
                if matches!(expr.kind, ExprKind::Nag { .. } | ExprKind::Call { .. }) {
                    let _ = self.force_value(val, expr.span)?;
                }
                Ok(Signal::None)
            }
        }
    }

    fn exec_bind(
        &mut self,
        mutable: bool,
        name: &str,
        value_expr: &Expr,
        span: Span,
        env: &Env,
    ) -> Result<(), TeenagerError> {
        let (chore_id, excuse) =
            self.register_chore(name.to_string(), ChoreKind::Binding, span.line);

        let cell = if self.config.grounded {
            self.drain_patience(3, span, None)?;
            let raw = self.eval_expr(value_expr, env)?;
            let forced = self.force_value(raw, value_expr.span)?;
            self.chores_forced_count += 1;
            self.set_chore_state(chore_id, ChoreState::Forced);
            Rc::new(RefCell::new(CellState::Ready(forced)))
        } else {
            self.backtalk(format!(
                "tossed `{name}` onto the bedroom floor — \"{excuse}\""
            ));
            Rc::new(RefCell::new(CellState::Pending {
                expr: value_expr.clone(),
                env: Rc::clone(env),
                chore_id: Some(chore_id),
                depth: 0,
                evaluating: false,
            }))
        };

        env.borrow_mut()
            .bindings
            .insert(name.to_string(), Binding { mutable, cell });
        Ok(())
    }

    fn exec_assign(
        &mut self,
        target: &AssignTarget,
        op: AssignOp,
        value_expr: &Expr,
        span: Span,
        env: &Env,
    ) -> Result<(), TeenagerError> {
        self.side_effect_epoch += 1;
        match target {
            AssignTarget::Var(name) => {
                let Some((holder_env, old_binding)) = lookup_binding_env(env, name) else {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: format!("who even is `{name}`? never heard of them"),
                        snark: "declare variables with `fine name = ...` before reassigning."
                            .to_string(),
                    });
                };
                if !old_binding.mutable {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: format!("`{name}` was declared with `ugh`, not changing it now"),
                        snark: "use `fine` instead of `ugh` if you're gonna be indecisive."
                            .to_string(),
                    });
                }

                match op {
                    AssignOp::Set => {
                        if self.config.grounded {
                            let raw = self.eval_expr(value_expr, env)?;
                            let forced = self.force_value(raw, value_expr.span)?;
                            holder_env.borrow_mut().bindings.insert(
                                name.clone(),
                                Binding {
                                    mutable: true,
                                    cell: Rc::new(RefCell::new(CellState::Ready(forced))),
                                },
                            );
                        } else {
                            let prev_depth = match &*old_binding.cell.borrow() {
                                CellState::Pending { depth, .. } => *depth,
                                CellState::Ready(_) => 0,
                            };
                            let snapshot_cell = if prev_depth >= 24 {
                                let forced = self.force_cell(&old_binding.cell, span)?;
                                Rc::new(RefCell::new(CellState::Ready(forced)))
                            } else {
                                Rc::clone(&old_binding.cell)
                            };
                            // Shadow `name` in a tiny snapshot frame so `x = x + 1` stays lazy
                            // while referencing the previous binding cell rather than cycling.
                            let thunk_env = EnvFrame::child(env);
                            thunk_env.borrow_mut().bindings.insert(
                                name.clone(),
                                Binding {
                                    mutable: false,
                                    cell: snapshot_cell,
                                },
                            );
                            let new_cell = Rc::new(RefCell::new(CellState::Pending {
                                expr: value_expr.clone(),
                                env: thunk_env,
                                chore_id: None,
                                depth: prev_depth + 1,
                                evaluating: false,
                            }));
                            holder_env.borrow_mut().bindings.insert(
                                name.clone(),
                                Binding {
                                    mutable: true,
                                    cell: new_cell,
                                },
                            );
                        }
                    }
                    AssignOp::AddAssign | AssignOp::SubAssign => {
                        let lhs = self.force_cell(&old_binding.cell, span)?;
                        let rhs_raw = self.eval_expr(value_expr, env)?;
                        let rhs = self.force_value(rhs_raw, value_expr.span)?;
                        let bin_op = if op == AssignOp::AddAssign {
                            BinaryOp::Add
                        } else {
                            BinaryOp::Sub
                        };
                        let updated = self.apply_binary_values(bin_op, lhs, rhs, span)?;
                        holder_env.borrow_mut().bindings.insert(
                            name.clone(),
                            Binding {
                                mutable: true,
                                cell: Rc::new(RefCell::new(CellState::Ready(updated))),
                            },
                        );
                    }
                }
                Ok(())
            }
            AssignTarget::Index { object, index } => {
                let obj_raw = self.eval_expr(object, env)?;
                let obj = self.force_value(obj_raw, object.span)?;
                let idx_raw = self.eval_expr(index, env)?;
                let idx_val = self.force_value(idx_raw, index.span)?;
                let rhs_raw = self.eval_expr(value_expr, env)?;
                let rhs = self.force_value(rhs_raw, value_expr.span)?;

                match obj {
                    Value::List(items) => {
                        let i = value_to_index(&idx_val, items.borrow().len(), index.span)?;
                        let new_val = match op {
                            AssignOp::Set => rhs,
                            AssignOp::AddAssign => {
                                let cur = items.borrow()[i].clone();
                                self.apply_binary_values(BinaryOp::Add, cur, rhs, span)?
                            }
                            AssignOp::SubAssign => {
                                let cur = items.borrow()[i].clone();
                                self.apply_binary_values(BinaryOp::Sub, cur, rhs, span)?
                            }
                        };
                        items.borrow_mut()[i] = new_val;
                        Ok(())
                    }
                    Value::Vibe(map) => {
                        let key = idx_val.to_string();
                        let new_val = match op {
                            AssignOp::Set => rhs,
                            AssignOp::AddAssign => {
                                let cur = map.borrow().get(&key).cloned().unwrap_or(Value::Ghosted);
                                self.apply_binary_values(BinaryOp::Add, cur, rhs, span)?
                            }
                            AssignOp::SubAssign => {
                                let cur = map.borrow().get(&key).cloned().unwrap_or(Value::Ghosted);
                                self.apply_binary_values(BinaryOp::Sub, cur, rhs, span)?
                            }
                        };
                        map.borrow_mut().insert(key, new_val);
                        Ok(())
                    }
                    other => Err(TeenagerError::Runtime {
                        span: object.span,
                        message: format!("can't index-assign into a {}", other.type_name()),
                        snark: "only lists and `@{...}` vibes have slots to overwrite.".to_string(),
                    }),
                }
            }
            AssignTarget::Field { object, field } => {
                let obj_raw = self.eval_expr(object, env)?;
                let obj = self.force_value(obj_raw, object.span)?;
                let rhs_raw = self.eval_expr(value_expr, env)?;
                let rhs = self.force_value(rhs_raw, value_expr.span)?;
                let Value::Vibe(map) = obj else {
                    return Err(TeenagerError::Runtime {
                        span: object.span,
                        message: format!("can't set `.{field}` on a {} value", obj.type_name()),
                        snark: "dot fields only live on `@{ ... }` vibes.".to_string(),
                    });
                };
                let new_val = match op {
                    AssignOp::Set => rhs,
                    AssignOp::AddAssign => {
                        let cur = map.borrow().get(field).cloned().unwrap_or(Value::Ghosted);
                        self.apply_binary_values(BinaryOp::Add, cur, rhs, span)?
                    }
                    AssignOp::SubAssign => {
                        let cur = map.borrow().get(field).cloned().unwrap_or(Value::Ghosted);
                        self.apply_binary_values(BinaryOp::Sub, cur, rhs, span)?
                    }
                };
                map.borrow_mut().insert(field.clone(), new_val);
                Ok(())
            }
        }
    }

    fn exec_bribe(&mut self, expr: &Expr, span: Span, env: &Env) -> Result<(), TeenagerError> {
        let raw = self.eval_expr(expr, env)?;
        let val = self.force_value(raw, expr.span)?;
        let fingerprint = format!("{}:{}", val.type_name(), val);

        if self.last_bribe.as_deref() == Some(fingerprint.as_str()) {
            self.restore_patience(5, format!("ugh, `{val}` AGAIN? be original (+5 patience)"));
            return Ok(());
        }
        self.last_bribe = Some(fingerprint);

        match val {
            Value::Text(s) => {
                let clean = s.trim().to_lowercase();
                if clean.is_empty() {
                    self.drain_patience(
                        5,
                        span,
                        Some("you literally bribed me with an empty string. rude.".to_string()),
                    )?;
                } else if matches!(clean.as_str(), "concert tickets" | "car keys" | "no curfew") {
                    self.restore_patience(
                        45,
                        format!("WAIT SERIOUSLY?? `{s}`?! ok best parent ever (+45 patience)"),
                    );
                } else if clean.contains("matcha")
                    || clean.contains("coffee")
                    || clean.contains("boba")
                    || clean.contains("pizza")
                    || clean.contains("taco")
                    || clean.contains("snack")
                {
                    self.restore_patience(
                        30,
                        format!("accepted `{s}` — mood instantly improved (+30 patience)"),
                    );
                } else {
                    self.restore_patience(22, format!("fine, i'll take `{s}` (+22 patience)"));
                }
            }
            Value::Number(n) => {
                if n <= 0.0 {
                    self.drain_patience(
                        10,
                        span,
                        Some(format!(
                            "`{n}` allowance?? that's literally financial hostility"
                        )),
                    )?;
                } else if n < 5.0 {
                    self.restore_patience(
                        8,
                        format!("${n}? what does that buy, half a sticker? (+8 patience)"),
                    );
                } else if n < 20.0 {
                    self.restore_patience(22, format!("pocketed ${n} allowance (+22 patience)"));
                } else {
                    self.restore_patience(
                        40,
                        format!("${n}?! say less, i'm locked in (+40 patience)"),
                    );
                }
            }
            other => {
                self.restore_patience(
                    15,
                    format!("weird bribe (`{other}`), but i'll keep it (+15 patience)"),
                );
            }
        }
        Ok(())
    }

    fn exec_scroll(&mut self, expr: &Expr, span: Span, env: &Env) -> Result<(), TeenagerError> {
        let raw = self.eval_expr(expr, env)?;
        let val = self.force_value(raw, expr.span)?;
        let Value::Number(mins_f) = val else {
            return Err(TeenagerError::Runtime {
                span: expr.span,
                message: "`scroll` expects a number of minutes".to_string(),
                snark: "example: `scroll 10`.".to_string(),
            });
        };
        let mins = (mins_f.round() as i32).max(0);
        if mins == 0 {
            self.drain_patience(
                2,
                span,
                Some("zero minutes of phone time is basically a punishment".to_string()),
            )?;
            return Ok(());
        }
        self.screen_time_mins += mins;
        let gain = if self.screen_time_mins > 180 {
            4
        } else {
            mins.clamp(2, 28)
        };
        let new_p = (self.patience + gain).clamp(0, MAX_PATIENCE);
        let msg = if self.screen_time_mins > 180 {
            format!(
                "doomscrolled {mins}m (brain rot setting in at {}m total, +{gain} -> {new_p}/100)",
                self.screen_time_mins
            )
        } else {
            format!("doomscrolled for {mins}m (+{gain} patience -> {new_p}/100)")
        };
        self.restore_patience(gain, msg);
        Ok(())
    }

    fn cram_current_scope(&mut self, env: &Env, span: Span) -> Result<(), TeenagerError> {
        let cells: Vec<LazyCell> = env
            .borrow()
            .bindings
            .values()
            .filter(|b| matches!(*b.cell.borrow(), CellState::Pending { .. }))
            .map(|b| Rc::clone(&b.cell))
            .collect();

        for cell in cells {
            let _ = self.force_cell(&cell, span)?;
        }
        self.flush_top_curfew(true)?;
        Ok(())
    }

    fn flush_top_curfew(&mut self, include_someday: bool) -> Result<(), TeenagerError> {
        let (later_blocks, someday_blocks) = match self.curfew_stack.last_mut() {
            Some(frame) => (
                std::mem::take(&mut frame.later),
                if include_someday {
                    std::mem::take(&mut frame.someday)
                } else {
                    Vec::new()
                },
            ),
            None => return Ok(()),
        };

        if !later_blocks.is_empty() {
            self.backtalk(format!(
                "WAIT IT'S 11:59 PM — panic-cramming {} `later` block(s)",
                later_blocks.len()
            ));
            for block in later_blocks.into_iter().rev() {
                self.chores_forced_count += 1;
                self.set_chore_state(block.chore_id, ChoreState::CrammedAtCurfew);
                let child = EnvFrame::child(&block.env);
                let sig = self.exec_block(&block.body, &child)?;
                if let Some(first) = block.body.first() {
                    self.reject_stray_signal(sig, first.span)?;
                }
            }
        }

        if !someday_blocks.is_empty() {
            if self.config.grounded || self.patience >= 50 {
                self.backtalk(format!(
                    "mood is {} ({}/100), so i'll actually knock out {} `someday` block(s)",
                    self.mood().label(),
                    self.patience,
                    someday_blocks.len()
                ));
                for block in someday_blocks {
                    self.chores_forced_count += 1;
                    self.set_chore_state(block.chore_id, ChoreState::CrammedAtCurfew);
                    let child = EnvFrame::child(&block.env);
                    let sig = self.exec_block(&block.body, &child)?;
                    if let Some(first) = block.body.first() {
                        self.reject_stray_signal(sig, first.span)?;
                    }
                }
            } else {
                self.backtalk(format!(
                    "too {} ({}/100) for extra credit — ghosting {} `someday` block(s)",
                    self.mood().label(),
                    self.patience,
                    someday_blocks.len()
                ));
                for block in someday_blocks {
                    self.set_chore_state(block.chore_id, ChoreState::Ghosted);
                }
            }
        }
        Ok(())
    }

    fn eval_expr(&mut self, expr: &Expr, env: &Env) -> Result<Value, TeenagerError> {
        match &expr.kind {
            ExprKind::Number(n) => Ok(Value::Number(*n)),
            ExprKind::Text(s) => Ok(Value::Text(s.clone())),
            ExprKind::Bool(b) => Ok(Value::Bool(*b)),
            ExprKind::Ghosted => Ok(Value::Ghosted),
            ExprKind::Var(name) => {
                let Some((_, binding)) = lookup_binding_env(env, name) else {
                    return Err(TeenagerError::Runtime {
                        span: expr.span,
                        message: format!("who even is `{name}`? never heard of them"),
                        snark: "check your spelling or bind it with `ugh` / `fine` first."
                            .to_string(),
                    });
                };
                self.force_cell(&binding.cell, expr.span)
            }
            ExprKind::List(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for item in items {
                    let raw = self.eval_expr(item, env)?;
                    vals.push(self.force_value(raw, item.span)?);
                }
                Ok(Value::List(Rc::new(RefCell::new(vals))))
            }
            ExprKind::Vibe(entries) => {
                let mut map = BTreeMap::new();
                for (k, v_expr) in entries {
                    let raw = self.eval_expr(v_expr, env)?;
                    map.insert(k.clone(), self.force_value(raw, v_expr.span)?);
                }
                Ok(Value::Vibe(Rc::new(RefCell::new(map))))
            }
            ExprKind::AnonChore { params, body } => {
                let fn_id = self.next_fn_id;
                self.next_fn_id += 1;
                Ok(Value::Chore(Rc::new(UserChore {
                    id: fn_id,
                    name: "anonymous".to_string(),
                    params: params.clone(),
                    body: body.clone(),
                    env: Rc::clone(env),
                })))
            }
            ExprKind::Nag {
                polite,
                expr: inner,
            } => self.eval_nag(*polite, inner, expr.span, env),
            ExprKind::Snooze(inner) => {
                let label = format!("snoozed (line {})", expr.span.line);
                let (chore_id, excuse) =
                    self.register_chore(label, ChoreKind::Snooze, expr.span.line);
                if self.config.grounded {
                    let raw = self.eval_expr(inner, env)?;
                    let forced = self.force_value(raw, inner.span)?;
                    self.set_chore_state(chore_id, ChoreState::Forced);
                    Ok(forced)
                } else {
                    self.backtalk(format!(
                        "hit snooze on expression at line {} — \"{excuse}\"",
                        expr.span.line
                    ));
                    let cell = Rc::new(RefCell::new(CellState::Pending {
                        expr: (**inner).clone(),
                        env: Rc::clone(env),
                        chore_id: Some(chore_id),
                        depth: 0,
                        evaluating: false,
                    }));
                    Ok(Value::Snoozed(cell))
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let raw = self.eval_expr(inner, env)?;
                let val = self.force_value(raw, inner.span)?;
                match op {
                    UnaryOp::Neg => match val {
                        Value::Number(n) => Ok(Value::Number(-n)),
                        other => Err(TeenagerError::Runtime {
                            span: expr.span,
                            message: format!("can't negate a {}", other.type_name()),
                            snark: "minus signs are for numbers.".to_string(),
                        }),
                    },
                    UnaryOp::Not => Ok(Value::Bool(!val.is_truthy())),
                }
            }
            ExprKind::Binary { op, left, right } => {
                // Short-circuit `and` / `or` so Teenager procrastinates on the right-hand side.
                if *op == BinaryOp::And {
                    let l_raw = self.eval_expr(left, env)?;
                    let l_val = self.force_value(l_raw, left.span)?;
                    if !l_val.is_truthy() {
                        return Ok(Value::Bool(false));
                    }
                    let r_raw = self.eval_expr(right, env)?;
                    let r_val = self.force_value(r_raw, right.span)?;
                    return Ok(Value::Bool(r_val.is_truthy()));
                }
                if *op == BinaryOp::Or {
                    let l_raw = self.eval_expr(left, env)?;
                    let l_val = self.force_value(l_raw, left.span)?;
                    if l_val.is_truthy() {
                        return Ok(Value::Bool(true));
                    }
                    let r_raw = self.eval_expr(right, env)?;
                    let r_val = self.force_value(r_raw, right.span)?;
                    return Ok(Value::Bool(r_val.is_truthy()));
                }

                let l_raw = self.eval_expr(left, env)?;
                let l_val = self.force_value(l_raw, left.span)?;
                let r_raw = self.eval_expr(right, env)?;
                let r_val = self.force_value(r_raw, right.span)?;
                self.apply_binary_values(*op, l_val, r_val, expr.span)
            }
            ExprKind::Call { callee, args } => self.eval_call(callee, args, expr.span, env),
            ExprKind::Index { object, index } => {
                let obj_raw = self.eval_expr(object, env)?;
                let obj = self.force_value(obj_raw, object.span)?;
                let idx_raw = self.eval_expr(index, env)?;
                let idx = self.force_value(idx_raw, index.span)?;
                match obj {
                    Value::List(items) => {
                        let i = value_to_index(&idx, items.borrow().len(), index.span)?;
                        let v = items.borrow()[i].clone();
                        self.force_value(v, expr.span)
                    }
                    Value::Text(s) => {
                        let chars: Vec<char> = s.chars().collect();
                        let i = value_to_index(&idx, chars.len(), index.span)?;
                        Ok(Value::Text(chars[i].to_string()))
                    }
                    Value::Vibe(map) => {
                        let key = idx.to_string();
                        let v = map.borrow().get(&key).cloned().unwrap_or(Value::Ghosted);
                        self.force_value(v, expr.span)
                    }
                    other => Err(TeenagerError::Runtime {
                        span: object.span,
                        message: format!("can't index into a {}", other.type_name()),
                        snark: "only lists, text, and `@{...}` vibes support `[...]`.".to_string(),
                    }),
                }
            }
            ExprKind::Field { object, field } => {
                let obj_raw = self.eval_expr(object, env)?;
                let obj = self.force_value(obj_raw, object.span)?;
                let Value::Vibe(map) = obj else {
                    return Err(TeenagerError::Runtime {
                        span: object.span,
                        message: format!("can't read `.{field}` on a {}", obj.type_name()),
                        snark: "dot fields only exist on `@{ ... }` vibes.".to_string(),
                    });
                };
                let v = map.borrow().get(field).cloned().unwrap_or(Value::Ghosted);
                self.force_value(v, expr.span)
            }
        }
    }

    fn eval_nag(
        &mut self,
        polite: bool,
        inner: &Expr,
        span: Span,
        env: &Env,
    ) -> Result<Value, TeenagerError> {
        if let ExprKind::Var(name) = &inner.kind
            && let Some((_, binding)) = lookup_binding_env(env, name)
        {
            let already_done = match &*binding.cell.borrow() {
                CellState::Pending { .. } => false,
                CellState::Ready(Value::Snoozed(sub)) => {
                    matches!(*sub.borrow(), CellState::Ready(_))
                }
                CellState::Ready(_) => true,
            };
            if already_done {
                let cost = if polite { 4 } else { 8 };
                self.drain_patience(
                    cost,
                    span,
                    Some(format!(
                        "i ALREADY did `{name}`, stop hovering over my shoulder (-{cost} patience)"
                    )),
                )?;
                return self.force_cell(&binding.cell, span);
            }
        }

        let cost = if polite { 2 } else { 5 };
        self.drain_patience(
            cost,
            span,
            Some(if polite {
                "since you asked nicely, doing it now".to_string()
            } else {
                "OKAY OKAY STOP NAGGING, doing it right now".to_string()
            }),
        )?;
        let raw = self.eval_expr(inner, env)?;
        self.force_value(raw, span)
    }

    fn force_value(&mut self, mut val: Value, span: Span) -> Result<Value, TeenagerError> {
        while let Value::Snoozed(cell) = val {
            val = self.force_cell(&cell, span)?;
        }
        Ok(val)
    }

    fn force_cell(&mut self, cell: &LazyCell, span: Span) -> Result<Value, TeenagerError> {
        let pending_snapshot = match &*cell.borrow() {
            CellState::Ready(v) => return self.force_value(v.clone(), span),
            CellState::Pending {
                expr,
                env,
                chore_id,
                evaluating,
                ..
            } => {
                if *evaluating {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: "circular procrastination detected — chore depends on itself"
                            .to_string(),
                        snark: "i'm going in circles here. fix your self-referencing `ugh`."
                            .to_string(),
                    });
                }
                (expr.clone(), Rc::clone(env), *chore_id)
            }
        };

        if let CellState::Pending { evaluating, .. } = &mut *cell.borrow_mut() {
            *evaluating = true;
        }

        let (thunk_expr, thunk_env, chore_id) = pending_snapshot;
        if let Some(id) = chore_id {
            let label = self
                .floor
                .iter()
                .find(|r| r.id == id)
                .map(|r| r.label.clone())
                .unwrap_or_else(|| "chore".to_string());
            self.chores_forced_count += 1;
            self.drain_patience(
                2,
                span,
                Some(format!("*sigh* actually computing `{label}` now")),
            )?;
        }

        let evaluated = match self.eval_expr(&thunk_expr, &thunk_env) {
            Ok(raw) => self.force_value(raw, thunk_expr.span),
            Err(err) => {
                if let CellState::Pending { evaluating, .. } = &mut *cell.borrow_mut() {
                    *evaluating = false;
                }
                return Err(err);
            }
        }?;

        if let Some(id) = chore_id {
            self.set_chore_state(id, ChoreState::Forced);
        }
        *cell.borrow_mut() = CellState::Ready(evaluated.clone());
        Ok(evaluated)
    }

    fn eval_call(
        &mut self,
        callee: &Expr,
        args: &[Expr],
        span: Span,
        env: &Env,
    ) -> Result<Value, TeenagerError> {
        // Special introspection forms inspect variables WITHOUT forcing them off the floor!
        if let ExprKind::Var(name) = &callee.kind
            && matches!(name.as_str(), "is_stalling" | "excuse")
            && lookup_binding_env(env, name).is_none()
        {
            return self.eval_special_introspection(name, args, span, env);
        }

        let raw_callee = self.eval_expr(callee, env)?;
        let fn_val = self.force_value(raw_callee, callee.span)?;

        match fn_val {
            Value::Builtin(name) => {
                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    let raw = self.eval_expr(a, env)?;
                    arg_vals.push(self.force_value(raw, a.span)?);
                }
                self.call_builtin(name, &arg_vals, span)
            }
            Value::Chore(chore) => {
                if args.len() != chore.params.len() {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: format!(
                            "chore `{}` wanted {} argument(s), you gave {}",
                            chore.name,
                            chore.params.len(),
                            args.len()
                        ),
                        snark: "read the chore instructions before bossing me around.".to_string(),
                    });
                }

                let mut arg_vals = Vec::with_capacity(args.len());
                for a in args {
                    let raw = self.eval_expr(a, env)?;
                    arg_vals.push(self.force_value(raw, a.span)?);
                }

                let cache_key: Option<Vec<CacheAtom>> =
                    arg_vals.iter().map(Value::cache_key).collect();

                if let Some(ref atoms) = cache_key
                    && let Some(cached) = self.memo_cache.get(&(chore.id, atoms.clone())).cloned()
                {
                    self.repeat_answers += 1;
                    let count = self.memo_snark_counts.entry(chore.id).or_insert(0);
                    *count += 1;
                    if *count <= 5 {
                        let rendered_args: Vec<String> =
                            arg_vals.iter().map(ToString::to_string).collect();
                        self.backtalk(format!(
                            "i literally JUST told you {}({}) is {}, stop asking",
                            chore.name,
                            rendered_args.join(", "),
                            cached
                        ));
                    }
                    return Ok(cached);
                }

                if self.call_depth >= MAX_CALL_DEPTH {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: format!(
                            "chore `{}` recursed {MAX_CALL_DEPTH} levels deep",
                            chore.name
                        ),
                        snark: "i'm dizzy from going in circles. add a base case.".to_string(),
                    });
                }

                self.drain_patience(1, span, None)?;
                let epoch_before = self.side_effect_epoch;
                let call_env = EnvFrame::child(&chore.env);
                for (param, val) in chore.params.iter().zip(arg_vals) {
                    call_env.borrow_mut().bindings.insert(
                        param.clone(),
                        Binding {
                            mutable: true,
                            cell: Rc::new(RefCell::new(CellState::Ready(val))),
                        },
                    );
                }

                self.call_depth += 1;
                self.curfew_stack.push(CurfewFrame::default());
                let body_res = self.exec_block(&chore.body, &call_env);
                let curfew_res = self.flush_top_curfew(true);
                self.curfew_stack.pop();
                self.call_depth -= 1;

                let sig = body_res?;
                curfew_res?;

                let result = match sig {
                    Signal::None => Value::Ghosted,
                    Signal::Here(v) | Signal::Bail(v) => v,
                    Signal::Ragequit(s) => {
                        return Err(TeenagerError::Runtime {
                            span: s,
                            message: "`ragequit` used outside a loop".to_string(),
                            snark: "use `bail` if you're trying to quit a `chore`.".to_string(),
                        });
                    }
                    Signal::ZoneOut(s) => {
                        return Err(TeenagerError::Runtime {
                            span: s,
                            message: "`zone_out` used outside a loop".to_string(),
                            snark: "save `zone_out` for loops.".to_string(),
                        });
                    }
                };

                if self.side_effect_epoch == epoch_before
                    && let Some(atoms) = cache_key
                {
                    self.memo_cache.insert((chore.id, atoms), result.clone());
                }
                Ok(result)
            }
            other => Err(TeenagerError::Runtime {
                span: callee.span,
                message: format!("`{other}` is a {}, not a `chore`", other.type_name()),
                snark: "stop trying to call random nouns like functions.".to_string(),
            }),
        }
    }

    fn eval_special_introspection(
        &mut self,
        name: &str,
        args: &[Expr],
        span: Span,
        env: &Env,
    ) -> Result<Value, TeenagerError> {
        if args.len() != 1 {
            return Err(TeenagerError::Runtime {
                span,
                message: format!("`{name}` expects exactly 1 argument"),
                snark: format!("write `{name}(some_var)`."),
            });
        }
        let arg = &args[0];
        let (stalling, chore_id) = match &arg.kind {
            ExprKind::Var(var_name) => {
                let Some((_, binding)) = lookup_binding_env(env, var_name) else {
                    return Err(TeenagerError::Runtime {
                        span: arg.span,
                        message: format!("who even is `{var_name}`? never heard of them"),
                        snark: "bind it with `ugh` or `fine` before checking on it.".to_string(),
                    });
                };
                inspect_cell_without_forcing(&binding.cell)
            }
            _ => {
                let val = self.eval_expr(arg, env)?;
                match val {
                    Value::Snoozed(cell) => inspect_cell_without_forcing(&cell),
                    _ => (false, None),
                }
            }
        };

        match name {
            "is_stalling" => Ok(Value::Bool(stalling)),
            "excuse" => {
                if !stalling {
                    Ok(Value::Text("already did it, chill".to_string()))
                } else if let Some(id) = chore_id
                    && let Some(rec) = self.floor.iter().find(|r| r.id == id)
                {
                    Ok(Value::Text(rec.excuse.clone()))
                } else {
                    Ok(Value::Text("in a minute, jeez".to_string()))
                }
            }
            _ => Ok(Value::Ghosted),
        }
    }

    fn call_builtin(
        &mut self,
        name: &str,
        args: &[Value],
        span: Span,
    ) -> Result<Value, TeenagerError> {
        match name {
            "floor" => {
                expect_arity(name, args, 0, span)?;
                let pending: Vec<Value> = self
                    .floor
                    .iter()
                    .filter(|r| r.state == ChoreState::OnTheFloor)
                    .map(|r| Value::Text(r.label.clone()))
                    .collect();
                Ok(Value::List(Rc::new(RefCell::new(pending))))
            }
            "mood" => {
                expect_arity(name, args, 0, span)?;
                Ok(Value::Text(self.mood().label().to_string()))
            }
            "patience" => {
                expect_arity(name, args, 0, span)?;
                Ok(Value::Number(f64::from(self.patience)))
            }
            "len" => {
                expect_arity(name, args, 1, span)?;
                let count = match &args[0] {
                    Value::Text(s) => s.chars().count(),
                    Value::List(l) => l.borrow().len(),
                    Value::Vibe(m) => m.borrow().len(),
                    other => {
                        return Err(TeenagerError::Runtime {
                            span,
                            message: format!("`len` doesn't work on a {}", other.type_name()),
                            snark: "measure text, a list, or a `@{...}` vibe.".to_string(),
                        });
                    }
                };
                Ok(Value::Number(count as f64))
            }
            "shove" => {
                expect_arity(name, args, 2, span)?;
                let Value::List(list) = &args[0] else {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: "`shove(list, item)` needs a list first".to_string(),
                        snark: "i can only shove stuff into a `[...]` list.".to_string(),
                    });
                };
                self.side_effect_epoch += 1;
                list.borrow_mut().push(args[1].clone());
                Ok(Value::List(Rc::clone(list)))
            }
            "yank" => {
                expect_arity(name, args, 1, span)?;
                let Value::List(list) = &args[0] else {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: "`yank(list)` needs a list".to_string(),
                        snark: "give me an actual list to yank from.".to_string(),
                    });
                };
                self.side_effect_epoch += 1;
                Ok(list.borrow_mut().pop().unwrap_or(Value::Ghosted))
            }
            "keys" => {
                expect_arity(name, args, 1, span)?;
                let Value::Vibe(map) = &args[0] else {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: "`keys(vibe)` needs a `@{...}` vibe".to_string(),
                        snark: "only vibes have named keys.".to_string(),
                    });
                };
                let ks = map.borrow().keys().cloned().map(Value::Text).collect();
                Ok(Value::List(Rc::new(RefCell::new(ks))))
            }
            "text" => {
                expect_arity(name, args, 1, span)?;
                Ok(Value::Text(args[0].to_string()))
            }
            "num" => {
                expect_arity(name, args, 1, span)?;
                match &args[0] {
                    Value::Number(n) => Ok(Value::Number(*n)),
                    Value::Bool(b) => Ok(Value::Number(if *b { 1.0 } else { 0.0 })),
                    Value::Text(s) => s.trim().parse::<f64>().map(Value::Number).map_err(|_| {
                        TeenagerError::Runtime {
                            span,
                            message: format!("`{s}` is literally not a number"),
                            snark: "don't ask `num(...)` to parse random words.".to_string(),
                        }
                    }),
                    other => Err(TeenagerError::Runtime {
                        span,
                        message: format!("can't turn `{other}` into a number"),
                        snark: "pass text or a number to `num(...)`.".to_string(),
                    }),
                }
            }
            "type_of" => {
                expect_arity(name, args, 1, span)?;
                Ok(Value::Text(args[0].type_name().to_string()))
            }
            "abs" => {
                expect_arity(name, args, 1, span)?;
                let n = expect_num(&args[0], span, "abs")?;
                Ok(Value::Number(n.abs()))
            }
            "round" => {
                expect_arity(name, args, 1, span)?;
                let n = expect_num(&args[0], span, "round")?;
                Ok(Value::Number(n.round()))
            }
            "min" => {
                expect_arity(name, args, 2, span)?;
                let a = expect_num(&args[0], span, "min")?;
                let b = expect_num(&args[1], span, "min")?;
                Ok(Value::Number(a.min(b)))
            }
            "max" => {
                expect_arity(name, args, 2, span)?;
                let a = expect_num(&args[0], span, "max")?;
                let b = expect_num(&args[1], span, "max")?;
                Ok(Value::Number(a.max(b)))
            }
            _ => Ok(Value::Ghosted),
        }
    }

    fn apply_binary_values(
        &self,
        op: BinaryOp,
        left: Value,
        right: Value,
        span: Span,
    ) -> Result<Value, TeenagerError> {
        match op {
            BinaryOp::Eq => Ok(Value::Bool(left.structural_eq(&right))),
            BinaryOp::NotEq => Ok(Value::Bool(!left.structural_eq(&right))),
            BinaryOp::Add => match (&left, &right) {
                (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a + b)),
                (Value::Text(a), other) => Ok(Value::Text(format!("{a}{other}"))),
                (other, Value::Text(b)) => Ok(Value::Text(format!("{other}{b}"))),
                (Value::List(a), Value::List(b)) => {
                    let mut out = a.borrow().clone();
                    out.extend(b.borrow().iter().cloned());
                    Ok(Value::List(Rc::new(RefCell::new(out))))
                }
                _ => Err(TeenagerError::Runtime {
                    span,
                    message: format!(
                        "can't add a {} and a {}",
                        left.type_name(),
                        right.type_name()
                    ),
                    snark: "addition works on numbers, text, or two lists.".to_string(),
                }),
            },
            BinaryOp::Sub => {
                let (a, b) = expect_num_pair(&left, &right, span, "-")?;
                Ok(Value::Number(a - b))
            }
            BinaryOp::Mul => match (&left, &right) {
                (Value::Number(a), Value::Number(b)) => Ok(Value::Number(a * b)),
                (Value::Text(s), Value::Number(n)) | (Value::Number(n), Value::Text(s)) => {
                    let count = (*n as isize).clamp(0, 10_000) as usize;
                    Ok(Value::Text(s.repeat(count)))
                }
                _ => Err(TeenagerError::Runtime {
                    span,
                    message: format!(
                        "can't multiply {} by {}",
                        left.type_name(),
                        right.type_name()
                    ),
                    snark: "multiply two numbers (or text * count).".to_string(),
                }),
            },
            BinaryOp::Div => {
                let (a, b) = expect_num_pair(&left, &right, span, "/")?;
                if b == 0.0 {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: "division by zero".to_string(),
                        snark:
                            "dividing by zero is literally illegal, even i paid attention that day."
                                .to_string(),
                    });
                }
                Ok(Value::Number(a / b))
            }
            BinaryOp::Rem => {
                let (a, b) = expect_num_pair(&left, &right, span, "%")?;
                if b == 0.0 {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: "modulo by zero".to_string(),
                        snark: "you can't take `% 0`, nice try.".to_string(),
                    });
                }
                Ok(Value::Number(a % b))
            }
            BinaryOp::Range | BinaryOp::RangeInclusive => {
                let (a, b) = expect_num_pair(&left, &right, span, "..")?;
                let start = a as i64;
                let end = b as i64;
                let inclusive = op == BinaryOp::RangeInclusive;
                let count = if inclusive {
                    (end - start + 1).max(0)
                } else {
                    (end - start).max(0)
                };
                if count > 20_000 {
                    return Err(TeenagerError::Runtime {
                        span,
                        message: format!("range `{start}..{end}` has {count} items — way too big"),
                        snark: "i'm not counting past twenty thousand for you.".to_string(),
                    });
                }
                let items: Vec<Value> = if inclusive {
                    (start..=end).map(|i| Value::Number(i as f64)).collect()
                } else {
                    (start..end).map(|i| Value::Number(i as f64)).collect()
                };
                Ok(Value::List(Rc::new(RefCell::new(items))))
            }
            BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                match (&left, &right) {
                    (Value::Number(a), Value::Number(b)) => {
                        let res = match op {
                            BinaryOp::Lt => a < b,
                            BinaryOp::LtEq => a <= b,
                            BinaryOp::Gt => a > b,
                            BinaryOp::GtEq => a >= b,
                            _ => false,
                        };
                        Ok(Value::Bool(res))
                    }
                    (Value::Text(a), Value::Text(b)) => {
                        let res = match op {
                            BinaryOp::Lt => a < b,
                            BinaryOp::LtEq => a <= b,
                            BinaryOp::Gt => a > b,
                            BinaryOp::GtEq => a >= b,
                            _ => false,
                        };
                        Ok(Value::Bool(res))
                    }
                    _ => Err(TeenagerError::Runtime {
                        span,
                        message: format!(
                            "can't compare {} with {}",
                            left.type_name(),
                            right.type_name()
                        ),
                        snark: "compare two numbers or two pieces of text.".to_string(),
                    }),
                }
            }
            BinaryOp::And | BinaryOp::Or => Ok(Value::Bool(false)),
        }
    }
}

fn lookup_binding_env(env: &Env, name: &str) -> Option<(Env, Binding)> {
    let mut cursor = Some(Rc::clone(env));
    while let Some(current) = cursor {
        let found = current.borrow().bindings.get(name).cloned();
        if let Some(b) = found {
            return Some((current, b));
        }
        let next = current.borrow().parent.clone();
        cursor = next;
    }
    None
}

fn inspect_cell_without_forcing(cell: &LazyCell) -> (bool, Option<usize>) {
    match &*cell.borrow() {
        CellState::Pending { chore_id, .. } => (true, *chore_id),
        CellState::Ready(Value::Snoozed(inner)) => inspect_cell_without_forcing(inner),
        CellState::Ready(_) => (false, None),
    }
}

fn expect_arity(
    name: &str,
    args: &[Value],
    expected: usize,
    span: Span,
) -> Result<(), TeenagerError> {
    if args.len() == expected {
        Ok(())
    } else {
        Err(TeenagerError::Runtime {
            span,
            message: format!("`{name}` takes {expected} argument(s), got {}", args.len()),
            snark: "count your arguments again.".to_string(),
        })
    }
}

fn expect_num(val: &Value, span: Span, context: &str) -> Result<f64, TeenagerError> {
    match val {
        Value::Number(n) => Ok(*n),
        other => Err(TeenagerError::Runtime {
            span,
            message: format!("`{context}` wanted a number, got {}", other.type_name()),
            snark: "pass an actual number.".to_string(),
        }),
    }
}

fn expect_num_pair(
    left: &Value,
    right: &Value,
    span: Span,
    op: &str,
) -> Result<(f64, f64), TeenagerError> {
    match (left, right) {
        (Value::Number(a), Value::Number(b)) => Ok((*a, *b)),
        _ => Err(TeenagerError::Runtime {
            span,
            message: format!(
                "`{op}` needs two numbers, got {} and {}",
                left.type_name(),
                right.type_name()
            ),
            snark: "do math on actual numbers.".to_string(),
        }),
    }
}

fn value_to_index(idx: &Value, len: usize, span: Span) -> Result<usize, TeenagerError> {
    let Value::Number(n) = idx else {
        return Err(TeenagerError::Runtime {
            span,
            message: format!("list index must be a number, got {}", idx.type_name()),
            snark: "use a whole number index like `xs[0]`.".to_string(),
        });
    };
    let raw = *n as isize;
    let resolved = if raw < 0 { (len as isize) + raw } else { raw };
    if resolved < 0 || (resolved as usize) >= len {
        return Err(TeenagerError::Runtime {
            span,
            message: format!("index {raw} is out of bounds for length {len}"),
            snark: "there's literally nothing in that slot.".to_string(),
        });
    }
    Ok(resolved as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_unreferenced_division_by_zero_thunk() {
        let src = r#"
            ugh doomed_math = 100 / 0
            ugh snack = "pretzels"
            say is_stalling(doomed_math)
            say snack
            say is_stalling(snack)
            say floor()
        "#;
        let report = run_source(src, RunConfig::default()).expect("lazy binding avoids crash");
        assert_eq!(
            report.stdout,
            vec!["fr", "pretzels", "cap", "[\"doomed_math\"]"]
        );
        assert_eq!(report.chores_completed, 1);
        assert_eq!(report.chores_ghosted, 1);
    }

    #[test]
    fn crams_later_blocks_in_lifo_order_at_curfew() {
        let src = r#"
            say "6:00 PM"
            later { say "11:59 PM submit" }
            later { say "11:55 PM write intro" }
            say "8:00 PM"
        "#;
        let report = run_source(src, RunConfig::default()).expect("valid run");
        assert_eq!(
            report.stdout,
            vec![
                "6:00 PM",
                "8:00 PM",
                "11:55 PM write intro",
                "11:59 PM submit"
            ]
        );
    }

    #[test]
    fn memoizes_pure_chores_with_snark() {
        let src = r#"
            chore fib(n) {
                if n <= 1 { here n }
                here fib(n - 1) + fib(n - 2)
            }
            say fib(10)
        "#;
        let report = run_source(src, RunConfig::default()).expect("memoized fib");
        assert_eq!(report.stdout, vec!["55"]);
        assert!(report.repeat_answers > 0);
        assert!(
            report
                .backtalk
                .iter()
                .any(|e| e.message.contains("i literally JUST told you"))
        );
    }

    #[test]
    fn slams_door_without_bribe_and_recovers_with_bribe() {
        let harsh = r#"
            fine total = 0
            drag i in 1..=120 {
                total += i
            }
            say total
        "#;
        let err = run_source(harsh, RunConfig::default()).expect_err("must slam door");
        assert!(matches!(err, TeenagerError::DoorSlammed { .. }));

        let bribed = r#"
            fine total = 0
            drag i in 1..=120 {
                if i == 50 { bribe "iced matcha" }
                if i == 95 { bribe "concert tickets" }
                total += i
            }
            say total
        "#;
        let report = run_source(bribed, RunConfig::default()).expect("bribed teenager finishes");
        assert_eq!(report.stdout, vec!["7260"]);
    }
}
