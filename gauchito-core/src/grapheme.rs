use ropey::RopeSlice;
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

// Where graphemes end is Unicode's rule, through the unicode-segmentation library. The rope keeps
// the text in pieces and a grapheme can straddle two, so these feed the library one piece at a
// time and go on across the seam. Taken almost line for line from ropey's graphemes_step.rs.

pub fn prev_grapheme_boundary(slice: &RopeSlice, byte_idx: usize) -> usize {
    let mut cursor = GraphemeCursor::new(byte_idx, slice.len(), true);
    let mut cur_byte = byte_idx;

    loop {
        // Take the piece of the rope that holds the byte before the cursor.
        let (chunk, chunk_start) = slice.chunk(cur_byte.saturating_sub(1));

        match cursor.prev_boundary(chunk, chunk_start) {
            // Reached the start of the text.
            Ok(None) => return 0,
            Ok(Some(byte_pos)) => return byte_pos,
            // The boundary is in an earlier piece: move there and ask again.
            Err(GraphemeIncomplete::PrevChunk) => cur_byte = chunk_start,
            // The rule needs to see earlier text to decide, such as the run of letters before
            // a flag. Hand it the piece that holds the byte it asks for.
            Err(GraphemeIncomplete::PreContext(needed)) => {
                let (ctx_chunk, ctx_start) = slice.chunk(needed.saturating_sub(1));
                cursor.provide_context(ctx_chunk, ctx_start);
            }
            _ => unreachable!(),
        }
    }
}

pub fn next_grapheme_boundary(slice: &RopeSlice, byte_idx: usize) -> usize {
    let mut cursor = GraphemeCursor::new(byte_idx, slice.len(), true);
    let mut cur_byte = byte_idx;

    loop {
        // Take the piece of the rope that holds the cursor.
        let (chunk, chunk_start) = slice.chunk(cur_byte);

        match cursor.next_boundary(chunk, chunk_start) {
            // Reached the end of the text.
            Ok(None) => return slice.len(),
            Ok(Some(byte_pos)) => return byte_pos,
            // The boundary is in a later piece: move there and ask again.
            Err(GraphemeIncomplete::NextChunk) => cur_byte = chunk_start + chunk.len(),
            Err(GraphemeIncomplete::PreContext(needed)) => {
                let (ctx_chunk, ctx_start) = slice.chunk(needed.saturating_sub(1));
                cursor.provide_context(ctx_chunk, ctx_start);
            }
            _ => unreachable!(),
        }
    }
}

// The start of the grapheme `byte_idx` is in; itself when it is already a boundary.
pub fn floor_grapheme_boundary(slice: &RopeSlice, byte_idx: usize) -> usize {
    if byte_idx >= slice.len() {
        return slice.len();
    }

    // Step to the end of the grapheme that holds the byte, then back to its start.
    prev_grapheme_boundary(slice, next_grapheme_boundary(slice, byte_idx))
}

// The end of the grapheme `byte_idx` is in; itself when it is already a boundary.
pub fn ceil_grapheme_boundary(slice: &RopeSlice, byte_idx: usize) -> usize {
    if byte_idx == 0 {
        return 0;
    }

    // Step to the start of the grapheme that holds the byte, then forward to its end.
    next_grapheme_boundary(slice, prev_grapheme_boundary(slice, byte_idx))
}

#[cfg(test)]
#[path = "tests/grapheme.rs"]
mod tests;
