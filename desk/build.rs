fn main() {
    println!("cargo:rerun-if-changed=assets/magpie.ico");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/magpie.ico").set("ProductName", "magpie").set("FileDescription", "magpie");
        r.compile().expect("the icon goes into the program");
    }
}
