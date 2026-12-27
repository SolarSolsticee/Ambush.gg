fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/ambush.ico").set_manifest_file("res/ambush.manifest").set("ProductName", "Ambush.gg").set("FileDescription", "Ambush.gg");
    r.compile().expect("resources");
}
