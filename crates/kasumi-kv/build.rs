fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "makoto-directory")]
    {
        let path = "makoto/directory/directory.c";
        println!("cargo:rerun-if-changed={path}");
        cc::Build::new()
            .file(path)
            .std("c11")
            .compile("kasumi_directory");
    }
}
