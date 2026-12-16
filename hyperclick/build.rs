use std::env;
use std::fs;
use std::path::PathBuf;

const ICON_SIZES: [usize; 6] = [16, 32, 48, 64, 128, 256];

#[inline]
fn point_in_tri(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = (px - b.0) * (a.1 - b.1) - (a.0 - b.0) * (py - b.1);
    let d2 = (px - c.0) * (b.1 - c.1) - (b.0 - c.0) * (py - c.1);
    let d3 = (px - a.0) * (c.1 - a.1) - (c.0 - a.0) * (py - a.1);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

fn sample_icon_pixel(u: f32, v: f32) -> [f32; 4] {
    let accent = [34.0_f32, 211.0_f32, 238.0_f32];
    let white = [244.0_f32, 244.0_f32, 246.0_f32];
    let dark_bg = [12.0_f32, 13.0_f32, 18.0_f32];

    let a = (0.25_f32, 0.23_f32);
    let b = (0.39_f32, 0.77_f32);
    let c = (0.51_f32, 0.55_f32);
    let d = (0.78_f32, 0.45_f32);

    let dx = (u - 0.5_f32).abs() * 2.0_f32;
    let dy = (v - 0.5_f32).abs() * 2.0_f32;
    let half = 0.90_f32;
    let rad = 0.28_f32;
    let inner = half - rad;
    let qx = (dx - inner).max(0.0_f32);
    let qy = (dy - inner).max(0.0_f32);
    let d_box = (qx * qx + qy * qy).sqrt() + (dx - inner).max(dy - inner).min(0.0_f32) - rad;

    if d_box > 0.045_f32 {
        return [0.0, 0.0, 0.0, 0.0];
    }

    let edge_alpha = ((0.045_f32 - d_box) / 0.045_f32).clamp(0.0_f32, 1.0_f32);
    let left_wing = point_in_tri(u, v, a, b, c);
    let right_wing = point_in_tri(u, v, a, c, d);
    let dist_tip = ((u - a.0).powi(2) + (v - a.1).powi(2)).sqrt();
    let spark_arc = dist_tip > 0.095_f32
        && dist_tip < 0.165_f32
        && u < 0.34_f32
        && v < 0.32_f32
        && !(u > a.0 && v > a.1);

    let rgb = if left_wing {
        white
    } else if right_wing || spark_arc {
        accent
    } else if d_box >= -0.075_f32 {
        accent
    } else {
        dark_bg
    };

    [rgb[0], rgb[1], rgb[2], edge_alpha]
}

fn render_icon_rgba(size: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let ss = if size <= 64 { 4usize } else { 2usize };
    let inv_pix = 1.0_f32 / (size as f32);
    let inv_sub = 1.0_f32 / (ss as f32);
    let samples = (ss * ss) as f32;

    for y in 0..size {
        for x in 0..size {
            let mut sum_r = 0.0_f32;
            let mut sum_g = 0.0_f32;
            let mut sum_b = 0.0_f32;
            let mut sum_a = 0.0_f32;

            for sy in 0..ss {
                for sx in 0..ss {
                    let u = ((x as f32) + ((sx as f32) + 0.5_f32) * inv_sub) * inv_pix;
                    let v = ((y as f32) + ((sy as f32) + 0.5_f32) * inv_sub) * inv_pix;
                    let px = sample_icon_pixel(u, v);
                    sum_r += px[0] * px[3];
                    sum_g += px[1] * px[3];
                    sum_b += px[2] * px[3];
                    sum_a += px[3];
                }
            }

            let avg_a = (sum_a / samples).clamp(0.0_f32, 1.0_f32);
            if sum_a > 1e-5_f32 {
                let r = (sum_r / sum_a).round().clamp(0.0_f32, 255.0_f32) as u8;
                let g = (sum_g / sum_a).round().clamp(0.0_f32, 255.0_f32) as u8;
                let b = (sum_b / sum_a).round().clamp(0.0_f32, 255.0_f32) as u8;
                let a = (avg_a * 255.0_f32).round().clamp(0.0_f32, 255.0_f32) as u8;
                rgba.extend_from_slice(&[r, g, b, a]);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }
    rgba
}

fn encode_dib_32bpp(size: usize, rgba: &[u8]) -> Vec<u8> {
    let and_stride = ((size + 31) / 32) * 4;
    let xor_bytes = size * size * 4;
    let and_bytes = and_stride * size;
    let mut dib = Vec::with_capacity(40 + xor_bytes + and_bytes);

    // BITMAPINFOHEADER (40 bytes)
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&(xor_bytes as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up BGRA XOR pixels
    for y in (0..size).rev() {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            dib.push(rgba[idx + 2]);
            dib.push(rgba[idx + 1]);
            dib.push(rgba[idx]);
            dib.push(rgba[idx + 3]);
        }
    }

    // Bottom-up 1bpp AND transparency mask
    for y in (0..size).rev() {
        let mut row = vec![0u8; and_stride];
        for x in 0..size {
            let alpha = rgba[(y * size + x) * 4 + 3];
            if alpha < 16 {
                row[x / 8] |= 1u8 << (7 - (x % 8));
            }
        }
        dib.extend_from_slice(&row);
    }

    dib
}

fn build_ico_file(images: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let count = images.len() as u16;
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6 + images.len() * 16;
    for (size, dib) in images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.push(dim);
        ico.push(dim);
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += dib.len();
    }
    for (_, dib) in images {
        ico.extend_from_slice(dib);
    }
    ico
}

fn push_res_dir_header(buf: &mut Vec<u8>, id_entries: u16) {
    buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
    buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
    buf.extend_from_slice(&id_entries.to_le_bytes()); // NumberOfIdEntries
}

fn push_res_dir_entry(buf: &mut Vec<u8>, id: u32, offset_to_data: u32) {
    buf.extend_from_slice(&id.to_le_bytes());
    buf.extend_from_slice(&offset_to_data.to_le_bytes());
}

fn build_rsrc_coff_object(images: &[(usize, Vec<u8>)], machine: u16, reloc_type: u16) -> Vec<u8> {
    let n = images.len();

    // RT_GROUP_ICON payload: NEWHEADER (6B) + N * GRPICONDIRENTRY (14B)
    let mut group_payload = Vec::with_capacity(6 + n * 14);
    group_payload.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    group_payload.extend_from_slice(&1u16.to_le_bytes()); // idType = 1 (Icon)
    group_payload.extend_from_slice(&(n as u16).to_le_bytes()); // idCount
    for (idx, (size, dib)) in images.iter().enumerate() {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        group_payload.push(dim);
        group_payload.push(dim);
        group_payload.push(0); // bColorCount
        group_payload.push(0); // bReserved
        group_payload.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        group_payload.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        group_payload.extend_from_slice(&(dib.len() as u32).to_le_bytes()); // dwBytesInRes
        group_payload.extend_from_slice(&((idx + 1) as u16).to_le_bytes()); // nID
    }

    // Compute offsets inside .rsrc section
    let root_off = 0usize;
    let root_len = 16 + 2 * 8;
    let type_icon_off = root_off + root_len;
    let type_icon_len = 16 + n * 8;
    let type_group_off = type_icon_off + type_icon_len;
    let type_group_len = 16 + 8;

    let icon_lang_off_base = type_group_off + type_group_len;
    let lang_dir_len = 16 + 8;
    let group_lang_off = icon_lang_off_base + n * lang_dir_len;

    let icon_data_entry_base = group_lang_off + lang_dir_len;
    let data_entry_len = 16usize;
    let group_data_entry_off = icon_data_entry_base + n * data_entry_len;

    let mut payload_cursor = (group_data_entry_off + data_entry_len + 3) & !3;
    let mut icon_payload_offs = Vec::with_capacity(n);
    for (_, dib) in images {
        icon_payload_offs.push(payload_cursor);
        payload_cursor = (payload_cursor + dib.len() + 3) & !3;
    }
    let group_payload_off = payload_cursor;
    let rsrc_total_len = (group_payload_off + group_payload.len() + 3) & !3;

    let mut rsrc = Vec::with_capacity(rsrc_total_len);
    let mut reloc_offsets = Vec::with_capacity(n + 1);

    // Level 1: Root directory (sorted ascending: RT_ICON = 3, RT_GROUP_ICON = 14)
    push_res_dir_header(&mut rsrc, 2);
    push_res_dir_entry(&mut rsrc, 3, 0x8000_0000 | (type_icon_off as u32));
    push_res_dir_entry(&mut rsrc, 14, 0x8000_0000 | (type_group_off as u32));

    // Level 2: RT_ICON directory (IDs 1..=N)
    push_res_dir_header(&mut rsrc, n as u16);
    for idx in 0..n {
        let lang_off = icon_lang_off_base + idx * lang_dir_len;
        push_res_dir_entry(&mut rsrc, (idx + 1) as u32, 0x8000_0000 | (lang_off as u32));
    }

    // Level 2: RT_GROUP_ICON directory (ID 1)
    push_res_dir_header(&mut rsrc, 1);
    push_res_dir_entry(&mut rsrc, 1, 0x8000_0000 | (group_lang_off as u32));

    // Level 3: Language directories (EN-US = 0x0409)
    for idx in 0..n {
        let entry_off = icon_data_entry_base + idx * data_entry_len;
        push_res_dir_header(&mut rsrc, 1);
        push_res_dir_entry(&mut rsrc, 0x0409, entry_off as u32);
    }
    push_res_dir_header(&mut rsrc, 1);
    push_res_dir_entry(&mut rsrc, 0x0409, group_data_entry_off as u32);

    // Leaf IMAGE_RESOURCE_DATA_ENTRY entries (OffsetToData uses ADDR32NB relocation)
    for (idx, (_, dib)) in images.iter().enumerate() {
        reloc_offsets.push(rsrc.len() as u32);
        rsrc.extend_from_slice(&(icon_payload_offs[idx] as u32).to_le_bytes());
        rsrc.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
    }
    reloc_offsets.push(rsrc.len() as u32);
    rsrc.extend_from_slice(&(group_payload_off as u32).to_le_bytes());
    rsrc.extend_from_slice(&(group_payload.len() as u32).to_le_bytes());
    rsrc.extend_from_slice(&0u32.to_le_bytes());
    rsrc.extend_from_slice(&0u32.to_le_bytes());

    while rsrc.len() % 4 != 0 {
        rsrc.push(0);
    }

    for (_, dib) in images {
        rsrc.extend_from_slice(dib);
        while rsrc.len() % 4 != 0 {
            rsrc.push(0);
        }
    }
    rsrc.extend_from_slice(&group_payload);
    while rsrc.len() % 4 != 0 {
        rsrc.push(0);
    }

    // Build full COFF object file
    let raw_data_ptr = 20u32 + 40u32;
    let reloc_ptr = raw_data_ptr + (rsrc.len() as u32);
    let symtab_ptr = reloc_ptr + ((reloc_offsets.len() * 10) as u32);

    let mut obj = Vec::with_capacity((symtab_ptr as usize) + 18 + 4);

    // IMAGE_FILE_HEADER (20 bytes)
    obj.extend_from_slice(&machine.to_le_bytes());
    obj.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    obj.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
    obj.extend_from_slice(&symtab_ptr.to_le_bytes()); // PointerToSymbolTable
    obj.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    obj.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    obj.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // IMAGE_SECTION_HEADER ".rsrc" (40 bytes)
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize
    obj.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    obj.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    obj.extend_from_slice(&raw_data_ptr.to_le_bytes()); // PointerToRawData
    obj.extend_from_slice(&reloc_ptr.to_le_bytes()); // PointerToRelocations
    obj.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    obj.extend_from_slice(&(reloc_offsets.len() as u16).to_le_bytes()); // NumberOfRelocations
    obj.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    obj.extend_from_slice(&0x4000_0040u32.to_le_bytes()); // INITIALIZED_DATA | MEM_READ

    // Section raw data
    obj.extend_from_slice(&rsrc);

    // Relocations (10 bytes each)
    for rva_off in reloc_offsets {
        obj.extend_from_slice(&rva_off.to_le_bytes()); // VirtualAddress
        obj.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex (.rsrc)
        obj.extend_from_slice(&reloc_type.to_le_bytes());
    }

    // Symbol table: 1 static section symbol for ".rsrc" (18 bytes)
    obj.extend_from_slice(b".rsrc\0\0\0");
    obj.extend_from_slice(&0u32.to_le_bytes()); // Value
    obj.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber (1-based)
    obj.extend_from_slice(&0u16.to_le_bytes()); // Type
    obj.push(3u8); // IMAGE_SYM_CLASS_STATIC
    obj.push(0u8); // NumberOfAuxSymbols

    // Empty COFF string table (4-byte length = 4)
    obj.extend_from_slice(&4u32.to_le_bytes());

    obj
}

fn find_windres() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("windres.exe"),
        PathBuf::from("windres"),
        PathBuf::from(r"C:\w64devkit\bin\windres.exe"),
        PathBuf::from("x86_64-w64-mingw32-windres"),
    ];
    for candidate in candidates {
        if let Ok(out) = std::process::Command::new(&candidate)
            .arg("--version")
            .output()
        {
            if out.status.success() {
                return Some(candidate);
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set"));
    let images: Vec<(usize, Vec<u8>)> = ICON_SIZES
        .iter()
        .map(|&sz| {
            let rgba = render_icon_rgba(sz);
            let dib = encode_dib_32bpp(sz, &rgba);
            (sz, dib)
        })
        .collect();

    let ico_path = out_dir.join("hyperclick.ico");
    fs::write(&ico_path, build_ico_file(&images)).expect("write hyperclick.ico");

    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| "x86_64".to_string());
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let obj_path = out_dir.join("hyperclick_icon.o");

    if target_env == "gnu" && arch == "x86_64" {
        if let Some(windres) = find_windres() {
            let ver = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.8.4".to_string());
            let mut parts = ver.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
            let v0 = parts.next().unwrap_or(0);
            let v1 = parts.next().unwrap_or(8);
            let v2 = parts.next().unwrap_or(4);
            let v3 = parts.next().unwrap_or(0);
            let rc_full = format!(
                "1 ICON \"hyperclick.ico\"\n\
                 1 VERSIONINFO\n\
                 FILEVERSION {v0},{v1},{v2},{v3}\n\
                 PRODUCTVERSION {v0},{v1},{v2},{v3}\n\
                 FILEFLAGSMASK 0x3fL\n\
                 FILEFLAGS 0x0L\n\
                 FILEOS 0x40004L\n\
                 FILETYPE 0x1L\n\
                 FILESUBTYPE 0x0L\n\
                 BEGIN\n\
                   BLOCK \"StringFileInfo\"\n\
                   BEGIN\n\
                     BLOCK \"040904B0\"\n\
                     BEGIN\n\
                       VALUE \"FileDescription\", \"HyperClick\"\n\
                       VALUE \"FileVersion\", \"{v0}.{v1}.{v2}.{v3}\"\n\
                       VALUE \"InternalName\", \"hyperclick.exe\"\n\
                       VALUE \"OriginalFilename\", \"hyperclick.exe\"\n\
                       VALUE \"ProductName\", \"HyperClick\"\n\
                       VALUE \"ProductVersion\", \"{v0}.{v1}.{v2}.{v3}\"\n\
                     END\n\
                   END\n\
                   BLOCK \"VarFileInfo\"\n\
                   BEGIN\n\
                     VALUE \"Translation\", 0x0409, 1200\n\
                   END\n\
                 END\n"
            );
            let rc_path = out_dir.join("hyperclick.rc");
            if fs::write(&rc_path, rc_full).is_ok() {
                let status = std::process::Command::new(&windres)
                    .args(["-O", "coff", "-i", "hyperclick.rc", "-o", "hyperclick_icon.o"])
                    .current_dir(&out_dir)
                    .status();
                if status.map(|s| s.success()).unwrap_or(false) && obj_path.is_file() {
                    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
                    return;
                }
            }
            if fs::write(&rc_path, "1 ICON \"hyperclick.ico\"\n").is_ok() {
                let status = std::process::Command::new(&windres)
                    .args(["-O", "coff", "-i", "hyperclick.rc", "-o", "hyperclick_icon.o"])
                    .current_dir(&out_dir)
                    .status();
                if status.map(|s| s.success()).unwrap_or(false) && obj_path.is_file() {
                    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
                    return;
                }
            }
        }
    }

    let (machine, reloc_type) = match arch.as_str() {
        "x86" => (0x014Cu16, 0x0007u16),     // IMAGE_REL_I386_DIR32NB
        "aarch64" => (0xAA64u16, 0x0002u16), // IMAGE_REL_ARM64_ADDR32NB
        _ => (0x8664u16, 0x0003u16),         // IMAGE_REL_AMD64_ADDR32NB
    };

    let obj_bytes = build_rsrc_coff_object(&images, machine, reloc_type);
    fs::write(&obj_path, obj_bytes).expect("write hyperclick_icon.o");

    println!("cargo:rustc-link-arg-bins={}", obj_path.display());
}
