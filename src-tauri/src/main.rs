// Evita que se abra una ventana de consola en Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    my_wallet_lib::run()
}
