fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut config = prost_build::Config::new();
    config.protoc_executable(protoc_bin_vendored::protoc_bin_path()?);
    // Tonic's generated connect(uri) would bypass Kasumi's hybrid TLS, client
    // identity and server pin checks. Supply the channel through grpc_channel.
    tonic_prost_build::configure()
        .build_transport(false)
        .compile_with_config(config, &["proto/kasumi.proto"], &["proto"])?;
    println!("cargo:rerun-if-changed=proto/kasumi.proto");
    Ok(())
}
