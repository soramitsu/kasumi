fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "makoto-pages")]
    {
        let path = "makoto/pages/page.c";
        println!("cargo:rerun-if-changed={path}");
        cc::Build::new()
            .file(path)
            .std("c11")
            .compile("kasumi_page");
    }
}
