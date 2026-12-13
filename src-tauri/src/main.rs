// En release, usa el subsistema "windows" para que no se abra una consola junto a
// la ventana. En debug se mantiene la consola para ver los logs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    systempulse_lib::run();
}
