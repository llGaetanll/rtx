use std::error::Error;
use std::fs;
use std::path::Path;

use rtx_prim::Point3;

/// Bytes before the first facet: 80 of free text, then the number of facets.
const HEADER_LEN: usize = 84;

/// Bytes in a facet: a normal, three vertices and two bytes of attributes.
const FACET_LEN: usize = 50;

/// Bytes in the normal that starts a facet.
const NORMAL_LEN: usize = 12;

/// Read the triangles of a binary STL file, with their vertices in the order stored. The
/// normals in the file are ignored. Fails on a text STL file.
pub fn load(path: &Path) -> Result<Vec<[Point3; 3]>, Box<dyn Error>> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;

    parse(&bytes).map_err(|e| format!("{}: {e}", path.display()).into())
}

/// Read the triangles from the contents of a binary STL file.
fn parse(bytes: &[u8]) -> Result<Vec<[Point3; 3]>, Box<dyn Error>> {
    if bytes.len() < HEADER_LEN {
        return Err("too short to be a binary STL file".into());
    }

    let (header, facets) = bytes.split_at(HEADER_LEN);
    let count = u32::from_le_bytes(header[80..].try_into()?) as usize;

    if facets.len() as u64 != count as u64 * FACET_LEN as u64 {
        return Err(format!(
            "not a binary STL file: {count} triangles do not fit its {} bytes",
            bytes.len()
        )
        .into());
    }

    Ok(facets.chunks_exact(FACET_LEN).map(vertices).collect())
}

/// The three vertices of a facet.
fn vertices(facet: &[u8]) -> [Point3; 3] {
    let float = |i: usize| {
        let at = NORMAL_LEN + 4 * i;
        f32::from_le_bytes([facet[at], facet[at + 1], facet[at + 2], facet[at + 3]])
    };

    [0, 3, 6].map(|i| Point3::new(float(i), float(i + 1), float(i + 2)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(triangles: &[[Point3; 3]]) -> Vec<u8> {
        let mut bytes = vec![0; 80];
        bytes.extend((triangles.len() as u32).to_le_bytes());

        for triangle in triangles {
            bytes.extend([0; NORMAL_LEN]);
            for vertex in triangle {
                for value in vertex.to_array() {
                    bytes.extend(value.to_le_bytes());
                }
            }
            bytes.extend([0; 2]);
        }

        bytes
    }

    #[test]
    fn vertices_are_read_in_order() {
        let triangles = [
            [Point3::ZERO, Point3::X, Point3::Y],
            [Point3::new(1.0, 2.0, 3.0), Point3::Z, Point3::NEG_X],
        ];

        assert_eq!(parse(&file(&triangles)).unwrap(), triangles);
    }

    #[test]
    fn a_truncated_file_is_rejected() {
        let bytes = file(&[[Point3::ZERO, Point3::X, Point3::Y]]);

        assert!(parse(&bytes[..bytes.len() - 1]).is_err());
        assert!(parse(&bytes[..40]).is_err());
    }

    #[test]
    fn a_text_file_is_rejected() {
        assert!(parse(&b"solid teapot\n  facet normal 0 0 1\n".repeat(10)).is_err());
    }
}
