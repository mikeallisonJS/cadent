//! Compiles the page's markup into the program.

fn main() {
    slint_build::compile("ui/general.slint").expect("the page compiles");
}
