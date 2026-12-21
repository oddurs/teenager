use teenager::examples::EXAMPLES;
use teenager::{ChoreState, RunConfig, TeenagerError, inspect_source, run_source};

#[test]
fn all_bundled_examples_execute_cleanly() {
    let mut transcript = String::new();
    for ex in EXAMPLES {
        let report = run_source(ex.source, RunConfig::default())
            .unwrap_or_else(|e| panic!("{}: {e}", ex.slug));
        transcript.push_str(&format!(
            "=== {} (mood: {}, patience: {}, done: {}, ghosted: {}, repeats: {}) ===\n",
            ex.slug,
            report.mood.label(),
            report.patience,
            report.chores_completed,
            report.chores_ghosted,
            report.repeat_answers
        ));
        for line in &report.stdout {
            transcript.push_str(line);
            transcript.push('\n');
        }
    }
    insta::assert_snapshot!("bundled_examples_stdout", transcript);
}

#[test]
fn boomer_keywords_produce_teenager_diagnostics() {
    let samples = [
        ("let_var", "let homework = 10"),
        ("function_kw", "function clean() { return 1 }"),
        ("bool_kw", "ugh ok = true"),
        ("null_kw", "ugh who = null"),
        ("else_kw", "if fr { say 1 } else { say 2 }"),
        ("print_kw", "print(\"hello\")"),
        ("bang_op", "ugh nope = !fr"),
    ];

    let mut rendered = String::new();
    for (label, code) in samples {
        let outcome = inspect_source(&format!("{label}.teen"), code, RunConfig::default());
        assert!(!outcome.ok, "{label} should fail");
        rendered.push_str(&format!("--- {label} ---\n"));
        rendered.push_str(outcome.diagnostic.as_deref().unwrap_or("missing"));
        rendered.push_str("\n\n");
    }
    insta::assert_snapshot!("boomer_diagnostics", rendered);
}

#[test]
fn grounded_mode_forces_lazy_bindings_immediately() {
    let code = r#"
        ugh trap = 100 / 0
        say "made it"
    "#;

    let lazy = run_source(code, RunConfig { grounded: false }).expect("lazy skips trap");
    assert_eq!(lazy.stdout, vec!["made it"]);
    assert_eq!(lazy.floor[0].state, ChoreState::Ghosted);

    let grounded_err =
        run_source(code, RunConfig { grounded: true }).expect_err("grounded forces trap");
    assert!(matches!(grounded_err, TeenagerError::Runtime { .. }));
}

#[test]
fn someday_runs_when_chill_and_ghosts_when_salty() {
    let salty_code = r#"
        someday {
            say "cleaned under the bed"
        }
        drag i in 1..=50 {
            whatever
        }
        say "mood: " + mood()
    "#;
    let salty = run_source(salty_code, RunConfig::default()).expect("runs");
    assert_eq!(salty.stdout, vec!["mood: salty"]);
    assert_eq!(salty.chores_ghosted, 1);

    let bribed_code = r#"
        someday {
            say "cleaned under the bed"
        }
        drag i in 1..=50 {
            whatever
        }
        bribe "iced coffee"
        say "mood: " + mood()
    "#;
    let chill = run_source(bribed_code, RunConfig::default()).expect("runs");
    assert_eq!(
        chill.stdout,
        vec!["mood: eye-rolling", "cleaned under the bed"]
    );
    assert_eq!(chill.chores_ghosted, 0);
}

#[test]
fn mutable_reassignment_stays_lazy_without_self_cycle() {
    let code = r#"
        fine x = 10
        x = x + 5
        x = x * 2
        say is_stalling(x)
        say x
        say is_stalling(x)
    "#;
    let rep = run_source(code, RunConfig::default()).expect("lazy reassignment chain");
    assert_eq!(rep.stdout, vec!["fr", "30", "cap"]);
}

#[test]
fn detects_genuine_self_reference_cycle() {
    let code = r#"
        ugh ouroboros = ouroboros + 1
        say ouroboros
    "#;
    let err = run_source(code, RunConfig::default()).expect_err("must catch cycle");
    let diag = err.format_diagnostic("cycle.teen", code);
    assert!(diag.contains("circular procrastination"));
}

#[test]
fn closures_vibes_and_loop_controls_work_together() {
    let code = r#"
        chore make_multiplier(factor) {
            here chore(n) {
                here n * factor
            }
        }

        ugh triple = make_multiplier(3)
        fine bag = []
        fine idx = 0

        nag_until idx >= 6 {
            idx += 1
            if idx == 2 {
                zone_out
            }
            if idx == 5 {
                ragequit
            }
            shove(bag, triple(idx))
        }

        say bag
    "#;
    let rep = run_source(code, RunConfig::default()).expect("closures + loops");
    assert_eq!(rep.stdout, vec!["[3, 9, 12]"]);
}

#[test]
fn diminishing_returns_on_repeated_identical_bribes() {
    let code = r#"
        drag i in 1..=45 { whatever }
        ugh before = patience()
        bribe "boba"
        ugh after_first = patience()
        bribe "boba"
        ugh after_second = patience()
        say (after_first - before) > (after_second - after_first)
    "#;
    let rep = run_source(code, RunConfig::default()).expect("bribes work");
    assert_eq!(rep.stdout, vec!["fr"]);
}
