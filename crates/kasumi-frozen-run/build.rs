fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "makoto-blocks")]
    {
        let path = "makoto/blocks/blocks.c";
        println!("cargo:rerun-if-changed={path}");
        cc::Build::new()
            .file(path)
            .std("c11")
            .compile("kasumi_blocks");
    }
}
