//! Explicit export of the actual renderer, keeping Settings previews in sync.
use super::art::cells;
use super::*;

const CHARACTERS: [(&str, Character); 7] = [
    ("crab", Character::Crab),
    ("cat", Character::Cat),
    ("fox", Character::Fox),
    ("capybara", Character::Capybara),
    ("mochi", Character::Mochi),
    ("girl", Character::Girl),
    ("santa", Character::Santa),
];

#[test]
#[ignore = "Explicitly regenerates Settings sprites and a local contact sheet, without windows or input"]
fn export_settings_mascot_previews() -> Result<()> {
    use std::fmt::Write;
    let output = std::env::var_os("MUELLE_MASCOT_EXPORT")
        .ok_or_else(|| anyhow::anyhow!("set MUELLE_MASCOT_EXPORT to an output folder"))?;
    let output = std::path::PathBuf::from(output);
    std::fs::create_dir_all(output.join("assets/mascots"))?;
    // idle, blink, happy, walk, wave, love, love-step. Keep the frame order
    // aligned with mascot-motion.ts; all pixels come from the production art.
    let poses = [
        (Face::Neutral, false),
        (Face::Sleep, false),
        (Face::Happy, false),
        (Face::Neutral, true),
        (Face::Happy, true),
        (Face::Love, false),
        (Face::Love, true),
    ];
    let mut source =
        String::from("// Generated from the Dock renderer by export_settings_mascot_previews.\n");
    for (name, _) in CHARACTERS {
        writeln!(
            source,
            "import {name} from \"./assets/mascots/{name}.png\";"
        )?;
    }
    writeln!(
        source,
        "\nexport const MASCOT_FRAME_COUNT = {};",
        poses.len()
    )?;
    source.push_str("export const MASCOT_PREVIEWS = {\n");
    for (name, character) in CHARACTERS {
        let (columns, rows) = cells(character);
        let (frame_width, height) = (columns as u32 * 4, rows as u32 * 4);
        let width = frame_width * poses.len() as u32;
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for (index, (face, step)) in poses.into_iter().enumerate() {
            let image = pose_image(character, face, step, 4);
            for y in 0..height {
                for x in 0..frame_width {
                    let from = ((y * frame_width + x) * 4) as usize;
                    let to = ((y * width + x + index as u32 * frame_width) * 4) as usize;
                    let p = &image.bgra[from..from + 4];
                    rgba[to..to + 4].copy_from_slice(&[p[2], p[1], p[0], p[3]]);
                }
            }
        }
        let mut encoder = png::Encoder::new(
            std::fs::File::create(output.join(format!("assets/mascots/{name}.png")))?,
            width,
            height,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&rgba)?;
        writeln!(
            source,
            "  {name}: {{ src: {name}, width: {columns}, height: {rows} }},"
        )?;
    }
    source.push_str("} as const;\n");
    std::fs::write(output.join("mascots.ts"), source)?;
    // The style act: each prop's two frames and the timeline they play.
    let mut style =
        String::from("// Generated from the Dock renderer by export_settings_mascot_previews.\n");
    for (name, _) in CHARACTERS {
        writeln!(
            style,
            "import {name} from \"./assets/mascots/{name}-style.png\";"
        )?;
    }
    style.push('\n');
    style.push_str(&groove::preview_timeline());
    style.push_str("\nexport const STYLE_PREVIEWS = {\n");
    for (name, character) in CHARACTERS {
        let image = groove::preview_strip(character, 4);
        let mut rgba = Vec::with_capacity(image.bgra.len());
        for p in image.bgra.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
        let mut encoder = png::Encoder::new(
            std::fs::File::create(output.join(format!("assets/mascots/{name}-style.png")))?,
            image.width,
            image.height,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(&rgba)?;
        writeln!(
            style,
            "  {name}: {{ src: {name}, face: {}, sways: {} }},",
            groove::preview_face(character),
            groove::preview_sways(character)
        )?;
    }
    style.push_str("} as const;\n");
    std::fs::write(output.join("mascot-style.ts"), style)?;
    // Contact sheet: five expressions × two stepping poses from the renderer.
    let (tile_w, tile_h) = (26 * 8, 29 * 8);
    let (width, height) = (tile_w * 5, tile_h * 2);
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for (i, face) in Face::ALL.into_iter().enumerate() {
        for (j, step) in [false, true].into_iter().enumerate() {
            let image = pose_image(Character::Santa, face, step, 8);
            for y in 0..image.height {
                for x in 0..image.width {
                    let from = ((y * image.width + x) * 4) as usize;
                    let to =
                        (((y + j as u32 * tile_h) * width + x + i as u32 * tile_w) * 4) as usize;
                    let p = &image.bgra[from..from + 4];
                    rgba[to..to + 4].copy_from_slice(&[p[2], p[1], p[0], p[3]]);
                }
            }
        }
    }
    let mut encoder = png::Encoder::new(
        std::fs::File::create(output.join("santa-poses.png"))?,
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&rgba)?;
    Ok(())
}
