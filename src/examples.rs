use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ExampleProgram {
    pub slug: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub source: &'static str,
}

pub const EXAMPLES: &[ExampleProgram] = &[
    ExampleProgram {
        slug: "homework_avoidance",
        title: "Homework avoidance",
        summary: "Leaves 100 / 0 on the bedroom floor and finishes curfew without evaluating it.",
        source: include_str!("../examples/homework_avoidance.teen"),
    },
    ExampleProgram {
        slug: "curfew_cram",
        title: "11:59 PM curfew cram",
        summary: "Pushes deferred blocks under the bed and runs them in reverse order at curfew.",
        source: include_str!("../examples/curfew_cram.teen"),
    },
    ExampleProgram {
        slug: "already_told_you",
        title: "Stop asking twice",
        summary: "Pure chore calls memoize automatically and complain when asked again.",
        source: include_str!("../examples/already_told_you.teen"),
    },
    ExampleProgram {
        slug: "fizzbuzz_bribe",
        title: "Bribe-powered FizzBuzz",
        summary: "Keeps a 20-turn loop from slamming the door with an iced matcha bribe.",
        source: include_str!("../examples/fizzbuzz_bribe.teen"),
    },
    ExampleProgram {
        slug: "drama_and_blame",
        title: "Drama and blame",
        summary: "Throws a dramatic excuse and deflects accountability with try_me and blame.",
        source: include_str!("../examples/drama_and_blame.teen"),
    },
];
