fn main() {
    println!("cargo:rerun-if-changed=shaders/swirl.vert");
    println!("cargo:rerun-if-changed=shaders/swirl.frag");
    println!("cargo:rerun-if-changed=../assets/logo_atlas.png");
}
