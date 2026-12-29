use macroquad::prelude::*;
use subarashi_player::registry::ProcKind;
use subarashi_player::render::wallpaper::generate_sized;

#[macroquad::main("wp")]
async fn main() {
    let names = ["moss", "misty", "pines", "stillwater", "dunes", "afternoon", "marbled", "plain"];
    for (kind, name) in ProcKind::ALL.iter().zip(names.iter()) {
        let img = generate_sized(*kind, 0.0, 480, 300);
        // export_png writes rows in storage order — flip for a true picture
        let mut fixed = Image::gen_image_color(480, 300, BLACK);
        for y in 0..300u32 {
            for x in 0..480u32 {
                fixed.set_pixel(x, 299 - y, img.get_pixel(x, y));
            }
        }
        fixed.export_png(&format!("/tmp/wp-{}.png", name));
    }
    eprintln!("written all");
}
