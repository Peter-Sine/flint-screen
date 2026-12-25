#![windows_subsystem = "windows"]
// The name of the program, as people see it
#![allow(non_snake_case)]

fn main() -> windows::core::Result<()> {
    flint_screen::app::run()
}
