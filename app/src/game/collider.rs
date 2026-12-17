use bevy::prelude::*;

#[derive(Component, Default, Clone, Copy)]
pub struct Collider {
    pub bounds: IRect,
    pub remain: Vec2,
    pub grounded: bool,
}

impl Collider {
    pub fn translate(&mut self, vec: IVec2) {
        self.bounds.min += vec;
        self.bounds.max += vec;
    }

    pub fn collides(&self, others: &Vec<(Entity, &Collider)>) -> Option<Entity> {
        others.iter().find(|(_, collider)|
            !collider.bounds.intersect(self.bounds).is_empty()).map(|entity| entity.0)
    }

    pub fn update_grounded(&mut self, others: &Vec<(Entity, &Collider)>) {
        let rect = self.bounds.union_point(self.bounds.min - IVec2::Y);
        self.grounded = others.iter().any(|(_, collider)| !collider.bounds.intersect(rect).is_empty());
    }
}

#[derive(EntityEvent)]
pub struct Collision {
    pub entity: Entity,
    pub target: Entity,
}
