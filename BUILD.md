# Individual Accessories v1.1.0 source

The source archive has complete PT-BR and English directories for the plugin binaries shipped in v1.1.0. The language builds share the same logic. The standalone Rust source alongside the archive is the shared accessory-card detector for review.

## Build on Windows x64

Use Rust 1.98.1 (MSVC target) and Visual Studio 2022 Build Tools with C++. Extract the source ZIP. Open an x64 Native Tools Command Prompt in the language directory you want to build. Set CL to /DRODA_GUARD /DRODA_TRANSACAO /DRODA_FOCO and run ponte/compilar.cmd. Output is target/hud/RodaHUD.asi. Run cargo test --workspace --offline --locked for the Rust checks. PE build timestamps can differ.

The VISE SDK copyright notice is preserved under ponte/sdk/LICENSE.VISE. No game files, compiled binaries, saves or test logs are included.
