fn main() {
    println!("cargo:rerun-if-changed=resources");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("auth.gresource");
    let status = std::process::Command::new("glib-compile-resources")
        .args(["resources/resources.xml", "--sourcedir=resources", "--target"])
        .arg(out).status().expect("glib-compile-resources must be installed");
    assert!(status.success());
}
