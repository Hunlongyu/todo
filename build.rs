use std::{env, error::Error, fs, path::PathBuf};

const ICON: &str = "assets/app.ico";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" || env::var("CARGO_CFG_TARGET_ENV")? != "msvc"
    {
        return Ok(());
    }

    let icon = fs::read(ICON).map_err(|err| format!("Cannot read {ICON}: {err}"))?;
    let resources = icon_resources(&icon).map_err(|err| format!("Invalid {ICON}: {err}"))?;
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("app-icon.res");
    fs::write(&output, resources)?;
    println!("cargo:rustc-link-arg-bins={}", output.display());
    Ok(())
}

// The Windows shell selects an RT_ICON through its RT_GROUP_ICON directory.
// The directory matches the ICO format except that file offsets become resource IDs.
fn icon_resources(icon: &[u8]) -> Result<Vec<u8>, &'static str> {
    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    if icon.len() < 6 || icon[..4] != [0, 0, 1, 0] {
        return Err("missing ICO header");
    }
    let count = u16::from_le_bytes([icon[4], icon[5]]);
    if count == 0 {
        return Err("empty icon directory");
    }
    let directory_end = 6 + usize::from(count) * 16;
    let directory = icon
        .get(6..directory_end)
        .ok_or("truncated icon directory")?;
    let mut group = icon[..6].to_vec();
    let mut resources = Vec::new();
    resource_record(&mut resources, 0, 0, &[]); // Required Win32 .res file signature.

    let (entries, _) = directory.as_chunks::<16>();
    for (id, entry) in (1..=count).zip(entries) {
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        if offset < directory_end || size == 0 {
            return Err("invalid image offset or size");
        }
        let image = icon
            .get(offset..)
            .and_then(|data| data.get(..size))
            .ok_or("truncated image")?;
        resource_record(&mut resources, RT_ICON, id, image);
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    resource_record(&mut resources, RT_GROUP_ICON, 1, &group);
    Ok(resources)
}

fn resource_record(output: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    // Numeric ordinals make the resource header exactly 32 bytes. All records
    // are language-neutral and have zero version, flags, and characteristics.
    output.extend_from_slice(&(data.len() as u32).to_le_bytes());
    output.extend_from_slice(&32_u32.to_le_bytes());
    for word in [u16::MAX, kind, u16::MAX, id] {
        output.extend_from_slice(&word.to_le_bytes());
    }
    output.extend_from_slice(&[0; 16]);
    output.extend_from_slice(data);
    output.resize(output.len().next_multiple_of(4), 0);
}
