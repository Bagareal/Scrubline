fn main() {
    // MuPDF's OCR (Tesseract) is C++. On Android it must use the NDK's libc++,
    // linked statically so the app does not need libc++_shared.so.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        println!("cargo:rustc-link-lib=c++_static");
        println!("cargo:rustc-link-lib=c++abi");
    }
}
