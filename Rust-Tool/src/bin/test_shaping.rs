use std::fs;
use rustybuzz::{Face, UnicodeBuffer};
use ttf_parser::{Face as TtfFace, GlyphId, OutlineBuilder};

struct TestBuilder {
    points_count: usize,
    contours_count: usize,
}

impl OutlineBuilder for TestBuilder {
    fn move_to(&mut self, _x: f32, _y: f32) {
        self.points_count += 1;
    }
    fn line_to(&mut self, _x: f32, _y: f32) {
        self.points_count += 1;
    }
    fn quad_to(&mut self, _x1: f32, _y1: f32, _x: f32, _y: f32) {
        self.points_count += 2;
    }
    fn curve_to(&mut self, _x1: f32, _y1: f32, _x2: f32, _y2: f32, _x: f32, _y: f32) {
        self.points_count += 3;
    }
    fn close(&mut self) {
        self.contours_count += 1;
    }
}

fn main() {
    let font_path = r"C:\Windows\Fonts\tahomabd.ttf";
    let data = fs::read(font_path).expect("failed to read font");
    
    let rb_face = Face::from_slice(&data, 0).expect("failed to parse rustybuzz face");
    let ttf_face = TtfFace::parse(&data, 0).expect("failed to parse ttf face");
    
    let test_clusters = ["ก", "น้ำ", "ที่", "ณ", "ญ", "กำ", "แ"];
    
    for cluster in &test_clusters {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(cluster);
        buffer.guess_segment_properties();
        let glyph_buffer = rustybuzz::shape(&rb_face, &[], buffer);
        
        let infos = glyph_buffer.glyph_infos();
        let positions = glyph_buffer.glyph_positions();
        
        println!("\nCluster: '{}' ({} subglyphs)", cluster, infos.len());
        for (info, pos) in infos.iter().zip(positions.iter()) {
            let gid = GlyphId(info.glyph_id as u16);
            let mut builder = TestBuilder { points_count: 0, contours_count: 0 };
            let bbox = ttf_face.outline_glyph(gid, &mut builder);
            println!("  glyph_id: {} x_advance: {} x_offset: {} y_offset: {} | points: {} contours: {} | bbox: {:?}", 
                info.glyph_id, pos.x_advance, pos.x_offset, pos.y_offset, builder.points_count, builder.contours_count, bbox);
        }
    }
}
