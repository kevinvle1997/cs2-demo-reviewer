#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Spot {
    pub fn distance(self, other: Self) -> f32 {
        let (x, y, z) = (self.x - other.x, self.y - other.y, self.z - other.z);
        (x * x + y * y + z * z).sqrt()
    }
}

const STANDING_EYE_HEIGHT: f32 = 64.06;
const CROUCH_DROP: f32 = 18.02;
const BODY_LOW: f32 = 16.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aim {
    pub pitch: f32,
    pub yaw: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Body {
    pub feet: Spot,
    pub duck: u8,
}

pub fn eye(feet: Spot, duck: u8) -> Spot {
    let crouched = f32::from(duck) / 255.0;
    Spot {
        z: feet.z + STANDING_EYE_HEIGHT - CROUCH_DROP * crouched,
        ..feet
    }
}

fn direction(aim: Aim) -> [f32; 3] {
    let (pitch, yaw) = (aim.pitch.to_radians(), aim.yaw.to_radians());
    [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        -pitch.sin(),
    ]
}

pub fn angle_off(aim: Aim, from: Spot, target: Spot) -> f32 {
    let to = [target.x - from.x, target.y - from.y, target.z - from.z];
    let length = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
    if length <= f32::EPSILON {
        return 0.0;
    }
    let way = direction(aim);
    let along = (way[0] * to[0] + way[1] * to[1] + way[2] * to[2]) / length;
    along.clamp(-1.0, 1.0).acos().to_degrees()
}

pub fn angle_off_body(aim: Aim, from: Spot, enemy: Body) -> f32 {
    let head = eye(enemy.feet, enemy.duck);
    let knees = Spot {
        z: enemy.feet.z + BODY_LOW,
        ..enemy.feet
    };
    let way = direction(aim);
    let flat = ((head.x - from.x).powi(2) + (head.y - from.y).powi(2)).sqrt();
    let flat_way = (way[0] * way[0] + way[1] * way[1]).sqrt().max(f32::EPSILON);
    let passes_at = from.z + way[2] / flat_way * flat;
    let nearest = Spot {
        z: passes_at.clamp(knees.z, head.z),
        ..head
    };
    angle_off(aim, from, nearest)
}
