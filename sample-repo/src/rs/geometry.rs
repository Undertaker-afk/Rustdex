//! Basic 2D geometry helpers.

pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub struct Rect {
    pub origin: Point,
    pub width: f64,
    pub height: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    pub fn distance(&self, other: &Point) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }
}

impl Rect {
    pub fn area(&self) -> f64 {
        self.width * self.height
    }

    pub fn diagonal(&self) -> f64 {
        let corner = Point::new(self.origin.x + self.width, self.origin.y + self.height);
        self.origin.distance(&corner)
    }
}

pub fn bounding_area(rects: &[Rect]) -> f64 {
    rects.iter().map(|r| r.area()).sum()
}
