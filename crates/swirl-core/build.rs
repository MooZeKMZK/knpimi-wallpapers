fn main() {
    for path in [
        "shaders/gles300/swirl.vert",
        "shaders/gles300/swirl.frag",
        "shaders/gl330/swirl.vert",
        "shaders/gl330/swirl.frag",
        "../../assets/logo_atlas.png",
        "../../assets/logos/knpimi_sygnet.png",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
}
