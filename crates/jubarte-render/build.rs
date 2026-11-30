// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Partition persisted discovery answers across unreleased matching-rule builds.
fn main() {
    // Stable FNV-1a over the discovery implementation and dependency manifest.
    // This is a cache identity, not a cryptographic authenticity claim.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for path in ["src/convert/font.rs", "Cargo.toml", "build.rs"] {
        println!("cargo:rerun-if-changed={path}");
        for byte in std::fs::read(path).expect("font rules source must be readable") {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    println!("cargo:rustc-env=JUBARTE_FONT_BUILD_ID={hash:016x}");
}
