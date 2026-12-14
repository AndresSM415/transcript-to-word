//! The Word document: title, link, then the paragraphs. Calibri 13 pt, 10 pt after each paragraph,
//! like the Python prototype.

use std::path::{Path, PathBuf};

use docx_rs::{Docx, LineSpacing, Paragraph, Run, RunFonts};

use super::{Error, Result};

const BODY_HALF_POINTS: usize = 26; // 13 pt
const TITLE_HALF_POINTS: usize = 32; // 16 pt
const LINK_HALF_POINTS: usize = 18; // 9 pt
const AFTER_TWIPS: u32 = 200; // 10 pt

pub fn write(title: &str, url: &str, paragraphs: &[Vec<String>], dir: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|e| Error::other(format!("no se pudo crear la carpeta: {e}")))?;
    let path = unique_path(dir, &safe_name(title));
    let font = RunFonts::new().ascii("Calibri").hi_ansi("Calibri").cs("Calibri").east_asia("Calibri");
    let mut doc = Docx::new().default_fonts(font).default_size(BODY_HALF_POINTS);
    doc = doc.add_paragraph(
        Paragraph::new()
            .add_run(Run::new().add_text(title).bold().size(TITLE_HALF_POINTS))
            .line_spacing(LineSpacing::new().after(80)),
    );
    doc = doc.add_paragraph(
        Paragraph::new()
            .add_run(Run::new().add_text(url).size(LINK_HALF_POINTS).color("6B7280"))
            .line_spacing(LineSpacing::new().after(AFTER_TWIPS * 2)),
    );
    for p in paragraphs {
        doc = doc.add_paragraph(
            Paragraph::new().add_run(Run::new().add_text(p.join(" "))).line_spacing(LineSpacing::new().after(AFTER_TWIPS)),
        );
    }
    let file = std::fs::File::create(&path).map_err(|e| Error::other(format!("no se pudo guardar el documento: {e}")))?;
    doc.build().pack(file).map_err(|e| Error::other(format!("no se pudo guardar el documento: {e}")))?;
    Ok(path)
}

/// Python `safe_name`: no characters Windows forbids, at most 120 chars, never empty.
pub fn safe_name(title: &str) -> String {
    let cleaned: String = title.chars().filter(|c| !r#"\/:*?"<>|"#.contains(*c) && !c.is_control()).collect();
    let trimmed: String = cleaned.trim().chars().take(120).collect();
    let trimmed = trimmed.trim().trim_end_matches('.').to_string();
    if trimmed.is_empty() {
        "transcripcion".into()
    } else {
        trimmed
    }
}

/// `name.docx`, or `name (2).docx`, `name (3).docx`… so nothing is ever overwritten.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(format!("{name}.docx"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{name} ({n}).docx"))).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("Lucas 8:40-44.  Cuando la fe es puesta a prueba  - Parte 1"),
                   "Lucas 840-44.  Cuando la fe es puesta a prueba  - Parte 1");
        assert_eq!(safe_name("  ¿Qué? <b>/\\|*  "), "¿Qué b");
        assert_eq!(safe_name("???"), "transcripcion");
        assert_eq!(safe_name(&"a".repeat(300)).len(), 120);
    }

    #[test]
    fn writes_docx_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("t2w-docx-{}", std::process::id()));
        let pars = vec![vec!["Hola.".to_string(), "¿Cómo están?".to_string()], vec!["Amén.".to_string()]];
        let a = write("Prueba: título", "https://youtu.be/XRmUMJJrAik", &pars, &dir).unwrap();
        let b = write("Prueba: título", "https://youtu.be/XRmUMJJrAik", &pars, &dir).unwrap();
        assert_eq!(a.file_name().unwrap(), "Prueba título.docx");
        assert_eq!(b.file_name().unwrap(), "Prueba título (2).docx");
        assert!(std::fs::metadata(&a).unwrap().len() > 1000);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
