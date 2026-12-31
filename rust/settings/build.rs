//! Compiles the windows' markup into the program.

fn main() {
    slint_build::compile("ui/app.slint").expect("the windows compile");
}
