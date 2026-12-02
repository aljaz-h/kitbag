//! Media checks: near-duplicate (similar) pictures, and files that are not what their
//! name claims or that are damaged. Everything is read-only.

use crate::disk::{walk_entries, Progress};
use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const IMAGE_EXTS: [&str; 6] = ["jpg", "jpeg", "png", "gif", "bmp", "webp"];
/// Skip huge files and cap the work so a whole drive does not take hours.
const MAX_IMAGE_BYTES: u64 = 40 * 1024 * 1024;
const MAX_IMAGES: usize = 20_000;

fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

// ------------------------------------------------------------ similar images

#[derive(Debug, Clone, Serialize)]
pub struct SimilarImage {
    pub path: String,
    pub size: u64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SimilarGroup {
    pub images: Vec<SimilarImage>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SimilarReport {
    pub groups: Vec<SimilarGroup>,
    pub images_checked: usize,
    /// Pictures that could not be opened (see `find_bad_files` for details).
    pub unreadable: usize,
    /// True when the picture limit was hit and some were not compared.
    pub truncated: bool,
}

/// 64-bit "difference hash": survives resizing, re-compression and small colour changes.
pub fn dhash(img: &image::DynamicImage) -> u64 {
    let small = img
        .resize_exact(9, 8, image::imageops::FilterType::Triangle)
        .to_luma8();
    let mut h = 0u64;
    for y in 0..8u32 {
        for x in 0..8u32 {
            h <<= 1;
            if small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0] {
                h |= 1;
            }
        }
    }
    h
}

/// Group pictures whose hashes differ by at most `max_distance` bits (0 = identical look,
/// 5 = very similar, 10 = loosely similar).
pub fn group_hashes(items: &[(u64, usize)], max_distance: u32) -> Vec<Vec<usize>> {
    let n = items.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut Vec<usize>, mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    for i in 0..n {
        for j in (i + 1)..n {
            if (items[i].0 ^ items[j].0).count_ones() <= max_distance {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                if a != b {
                    parent[a] = b;
                }
            }
        }
    }
    let mut map: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for i in 0..n {
        let r = find(&mut parent, i);
        map.entry(r).or_default().push(items[i].1);
    }
    let mut groups: Vec<Vec<usize>> = map.into_values().filter(|g| g.len() > 1).collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
    groups
}

pub fn find_similar_images(root: &Path, max_distance: u32, p: &Progress) -> SimilarReport {
    let mut files: Vec<(PathBuf, u64)> = Vec::new();
    let mut truncated = false;
    walk_entries(root, p, &mut |e, is_dir| {
        if is_dir || !IMAGE_EXTS.contains(&ext_of(&e.path()).as_str()) {
            return;
        }
        if let Ok(md) = e.metadata() {
            if md.len() == 0 || md.len() > MAX_IMAGE_BYTES {
                return;
            }
            if files.len() >= MAX_IMAGES {
                truncated = true;
                return;
            }
            files.push((e.path(), md.len()));
        }
    });
    let mut report = SimilarReport { truncated, ..Default::default() };
    let mut infos: Vec<SimilarImage> = Vec::new();
    let mut hashes: Vec<(u64, usize)> = Vec::new();
    for (path, size) in files {
        if p.is_cancelled() {
            break;
        }
        p.tick(0);
        match image::open(&path) {
            Ok(img) => {
                p.add_bytes(size);
                hashes.push((dhash(&img), infos.len()));
                infos.push(SimilarImage {
                    path: path.to_string_lossy().into_owned(),
                    size,
                    width: img.width(),
                    height: img.height(),
                });
            }
            Err(_) => report.unreadable += 1,
        }
    }
    report.images_checked = infos.len();
    for g in group_hashes(&hashes, max_distance) {
        let mut images: Vec<SimilarImage> = g.into_iter().map(|i| infos[i].clone()).collect();
        // Biggest picture first: usually the one to keep.
        images.sort_by_key(|i| std::cmp::Reverse((i.width as u64) * (i.height as u64)));
        report.groups.push(SimilarGroup { images });
    }
    report
}

// ------------------------------------------------------------------ bad files

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub enum BadKind {
    /// Name says one type, contents say another (or nothing recognisable).
    WrongExtension,
    /// A picture whose data cannot be decoded.
    DamagedImage,
}

#[derive(Debug, Clone, Serialize)]
pub struct BadFile {
    pub path: String,
    pub kind: BadKind,
    pub detail: String,
}

/// Identify a file type from its first bytes. Returns a short family name.
pub fn sniff(head: &[u8]) -> Option<&'static str> {
    let starts = |s: &[u8]| head.starts_with(s);
    if starts(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if starts(&[0xFF, 0xD8, 0xFF]) {
        Some("jpeg")
    } else if starts(b"GIF8") {
        Some("gif")
    } else if starts(b"%PDF") {
        Some("pdf")
    } else if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") {
        Some("zip")
    } else if starts(b"MZ") {
        Some("exe")
    } else if starts(b"7z\xBC\xAF\x27\x1C") {
        Some("7z")
    } else if starts(b"Rar!") {
        Some("rar")
    } else if starts(b"RIFF") && head.len() >= 12 && &head[8..12] == b"WEBP" {
        Some("webp")
    } else if starts(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

/// The type a file extension promises, for the formats we can verify.
pub fn expected_type(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "pdf" => "pdf",
        "zip" | "docx" | "xlsx" | "pptx" | "jar" | "apk" | "odt" | "ods" => "zip",
        "exe" | "dll" | "sys" => "exe",
        "7z" => "7z",
        "rar" => "rar",
        "webp" => "webp",
        _ => return None,
    })
}

pub fn find_bad_files(root: &Path, p: &Progress) -> Vec<BadFile> {
    let mut paths: Vec<PathBuf> = Vec::new();
    walk_entries(root, p, &mut |e, is_dir| {
        if !is_dir && expected_type(&ext_of(&e.path())).is_some() {
            paths.push(e.path());
        }
    });
    let mut out = Vec::new();
    for path in paths {
        if p.is_cancelled() {
            break;
        }
        p.tick(0);
        let ext = ext_of(&path);
        let Some(want) = expected_type(&ext) else { continue };
        let mut head = [0u8; 16];
        let n = match File::open(&path).and_then(|mut f| f.read(&mut head)) {
            Ok(n) => n,
            Err(_) => {
                p.skip();
                continue;
            }
        };
        if n == 0 {
            continue; // empty placeholder files are common and not "wrong"
        }
        let got = sniff(&head[..n]);
        if got != Some(want) {
            let detail = match got {
                Some(g) => format!("named .{ext} but the contents look like {g}"),
                None => format!("named .{ext} but the contents are not a valid {want} file"),
            };
            out.push(BadFile { path: path.to_string_lossy().into_owned(), kind: BadKind::WrongExtension, detail });
            continue;
        }
        if IMAGE_EXTS.contains(&ext.as_str()) && image::open(&path).is_err() {
            out.push(BadFile {
                path: path.to_string_lossy().into_owned(),
                kind: BadKind::DamagedImage,
                detail: "picture data is damaged or cut short".into(),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{DynamicImage, ImageBuffer, Rgb};

    fn gradient(w: u32, h: u32, invert: bool) -> DynamicImage {
        DynamicImage::ImageRgb8(ImageBuffer::from_fn(w, h, |x, _| {
            let v = (x * 255 / w) as u8;
            let v = if invert { 255 - v } else { v };
            Rgb([v, v, v])
        }))
    }

    #[test]
    fn same_picture_at_different_size_hashes_close() {
        let a = dhash(&gradient(200, 120, false));
        let b = dhash(&gradient(100, 60, false));
        assert!((a ^ b).count_ones() <= 4);
        let c = dhash(&gradient(200, 120, true));
        assert!((a ^ c).count_ones() > 20);
    }

    #[test]
    fn groups_only_similar_hashes() {
        let items = [(0u64, 0usize), (1, 1), (u64::MAX, 2), (u64::MAX - 1, 3), (0xF0F0_F0F0_F0F0_F0F0, 4)];
        let g = group_hashes(&items, 3);
        assert_eq!(g.len(), 2);
        assert!(g.iter().any(|x| x.contains(&0) && x.contains(&1)));
        assert!(g.iter().any(|x| x.contains(&2) && x.contains(&3)));
    }

    #[test]
    fn finds_similar_images_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        gradient(200, 120, false).save(dir.path().join("a.png")).unwrap();
        gradient(100, 60, false).save(dir.path().join("a_small.png")).unwrap();
        gradient(200, 120, true).save(dir.path().join("other.png")).unwrap();
        let r = find_similar_images(dir.path(), 5, &Progress::new());
        assert_eq!(r.images_checked, 3);
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.groups[0].images.len(), 2);
        assert!(r.groups[0].images[0].width >= r.groups[0].images[1].width);
    }

    #[test]
    fn detects_wrong_extension_and_damaged_images() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        gradient(20, 20, false).save(d.join("good.png")).unwrap();
        std::fs::write(d.join("fake.pdf"), b"this is not a pdf").unwrap();
        std::fs::copy(d.join("good.png"), d.join("really_png.jpg")).unwrap();
        let png = std::fs::read(d.join("good.png")).unwrap();
        std::fs::write(d.join("cut.png"), &png[..png.len() / 2]).unwrap();
        std::fs::write(d.join("empty.zip"), b"").unwrap();
        let bad = find_bad_files(d, &Progress::new());
        let names: Vec<String> = bad.iter().map(|b| Path::new(&b.path).file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"fake.pdf".into()));
        assert!(names.contains(&"really_png.jpg".into()));
        assert!(names.contains(&"cut.png".into()));
        assert!(!names.contains(&"good.png".into()));
        assert!(!names.contains(&"empty.zip".into()));
        let cut = bad.iter().find(|b| b.path.ends_with("cut.png")).unwrap();
        assert_eq!(cut.kind, BadKind::DamagedImage);
    }

    #[test]
    fn sniffs_known_signatures() {
        assert_eq!(sniff(b"%PDF-1.7"), Some("pdf"));
        assert_eq!(sniff(b"PK\x03\x04abc"), Some("zip"));
        assert_eq!(sniff(b"hello"), None);
    }
}
