use crate::{
    Error,
    xml::{GroupXml, ModelXml, ParticleXml, VoxelXml},
};
use std::collections::HashMap;

/// Non-fatal observations about the original bindings.
#[derive(Debug, Default)]
pub struct Diagnostics {
    /// Number of voxels with no assignment.
    pub unbound_voxels: usize,
    /// Number of assignments after a voxel's first assignment.
    pub duplicate_bindings: usize,
    /// Group indices outside a caller-supplied constraint range, in file order.
    pub ignored_groups: Vec<usize>,
}

/// Resolved skeleton with the original geometry and binding tables.
#[derive(Debug)]
pub struct Model {
    /// Integer positions and sRGB colours in source order, including unbound voxels.
    pub voxels: Vec<VoxelXml>,
    /// Rest positions with original IDs in frame order.
    pub particles: Vec<ParticleXml>,
    /// Dense endpoint pairs in source stick order.
    pub sticks: Vec<(usize, usize)>,
    /// Original assignments, including repeated references.
    pub groups: Vec<GroupXml>,
    /// First constraint index per voxel, before any caller-specific filtering.
    pub first_bindings: Vec<Option<u32>>,
    /// Binding statistics and any groups ignored by explicit request.
    pub diagnostics: Diagnostics,
}

impl Model {
    /// Decode and validate all references.
    pub fn from_xml(text: &str) -> Result<Self, Error> {
        ModelXml::from_xml(text)?.validate()
    }
}

impl ModelXml {
    /// Read the original records without resolving references.
    pub fn from_xml(text: &str) -> Result<Self, Error> {
        crate::decode(text, "model")
    }

    /// Resolve all particle, constraint and voxel references.
    pub fn validate(self) -> Result<Model, Error> {
        self.resolve(None)
    }

    /// For consumers supporting only a prefix of constraints, tolerate missing
    /// sticks at indices greater than or equal to `limit`. Those groups still
    /// claim their voxels. Filter first bindings by the same limit before use.
    /// Always check every voxel reference and every stick endpoint.
    pub fn validate_constraints(self, limit: usize) -> Result<Model, Error> {
        self.resolve(Some(limit))
    }

    fn resolve(self, limit: Option<usize>) -> Result<Model, Error> {
        let particles = self.skeleton.particles;
        let mut indices = HashMap::with_capacity(particles.len());
        for (index, p) in particles.iter().enumerate() {
            if indices.insert(p.id, index).is_some() {
                return Err(Error::DuplicateParticle { id: p.id });
            }
        }
        let mut sticks = Vec::with_capacity(self.skeleton.sticks.len());
        for (stick, s) in self.skeleton.sticks.into_iter().enumerate() {
            let resolve = |id| {
                indices
                    .get(&id)
                    .copied()
                    .ok_or(Error::UnknownParticle { stick, id })
            };
            sticks.push((resolve(s.a)?, resolve(s.b)?));
        }
        let voxels = self.voxels.voxels;
        let groups = self.bindings.groups;
        let mut first_bindings = vec![None; voxels.len()];
        let mut diagnostics = Diagnostics {
            unbound_voxels: voxels.len(),
            ..Default::default()
        };
        for (group, g) in groups.iter().enumerate() {
            let stick = g.constraint_index as usize;
            if limit.is_some_and(|limit| stick >= limit) {
                diagnostics.ignored_groups.push(group);
            } else if stick >= sticks.len() {
                return Err(Error::MissingStick { group, stick });
            }
            for reference in &g.voxel_refs {
                let voxel = reference.index;
                let first = first_bindings.get_mut(voxel).ok_or(Error::MissingVoxel {
                    group,
                    stick,
                    voxel,
                })?;
                if first.is_some() {
                    diagnostics.duplicate_bindings += 1;
                } else {
                    *first = Some(g.constraint_index);
                    diagnostics.unbound_voxels -= 1;
                }
            }
        }
        Ok(Model {
            voxels,
            particles,
            sticks,
            groups,
            first_bindings,
            diagnostics,
        })
    }
}
