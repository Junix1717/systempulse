// Script de compilacion: Cargo lo ejecuta antes de compilar el crate.
// tauri-build lee tauri.conf.json y las capabilities, genera los esquemas de
// permisos y embebe el icono y el manifiesto de Windows en el ejecutable.
fn main() {
    tauri_build::build()
}
