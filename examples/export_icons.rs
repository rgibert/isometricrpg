//! Regenerates the icon images from `src/icon.rs`:
//! `cargo run --example export_icons`.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

fn write_png(path: &Path, size: u32, pixels: &[u8]) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create icon folder");
    }
    let file = File::create(path).expect("create icon file");
    let mut encoder = png::Encoder::new(BufWriter::new(file), size, size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("write png header");
    writer.write_image_data(pixels).expect("write png data");
    println!("wrote {}", path.display());
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    write_png(
        &root.join("art/icon-1024.png"),
        1024,
        &thornvale::icon::render(1024, false),
    );
    let densities = [
        ("mdpi", 108),
        ("hdpi", 162),
        ("xhdpi", 216),
        ("xxhdpi", 324),
        ("xxxhdpi", 432),
    ];
    for (name, size) in densities {
        let path = root.join(format!(
            "app/src/main/res/mipmap-{name}/ic_launcher_foreground.png"
        ));
        write_png(&path, size, &thornvale::icon::render(size, true));
    }
}
