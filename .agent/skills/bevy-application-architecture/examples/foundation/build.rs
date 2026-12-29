#[cfg(feature = "desktop")]
fn main() -> std::process::ExitCode {
    bevy_fluent_typed::build()
}

#[cfg(not(feature = "desktop"))]
fn main() {}
