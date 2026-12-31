use std::collections::HashSet;

use historian_data::Tag;

/// Parts of a name that become levels of the tree, at most. The rest stays in one piece.
const MAX_LEVELS: usize = 16;

/// Something that can be selected in the tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Node {
    /// All tags whose names begin with this and a `/`.
    Folder(String),
    /// The tag with this name.
    Tag(String),
}

/// A part of the tree.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Branch<'a> {
    Folder {
        path: &'a str,
        title: &'a str,
        branches: Vec<Branch<'a>>,
    },
    Tag {
        title: &'a str,
        tag: &'a Tag,
    },
}

/// Those of the tags that contain every word of the query in their name or description, in any case.
pub(crate) fn find<'a>(tags: &'a [Tag], query: &str) -> Vec<&'a Tag> {
    let query = query.to_lowercase();
    let matches = |tag: &&Tag| {
        let text = format!("{}\n{}", tag.name, tag.description).to_lowercase();
        query.split_whitespace().all(|word| text.contains(word))
    };
    tags.iter().filter(matches).collect()
}

/// Puts tags with the same beginning together. They have to be sorted by name.
pub(crate) fn branches<'a>(tags: &[&'a Tag]) -> Vec<Branch<'a>> {
    level(tags, 0, 1)
}

/// `start` is where the names differ from what is above this level.
fn level<'a>(tags: &[&'a Tag], start: usize, number: usize) -> Vec<Branch<'a>> {
    let mut branches = Vec::new();
    let mut rest = tags;
    while let Some((tag, others)) = rest.split_first() {
        let title = tag.name.get(start..).unwrap_or_default();
        let folder = title.split_once('/').filter(|_| number < MAX_LEVELS);
        let Some((title, _)) = folder else {
            branches.push(Branch::Tag { title, tag });
            rest = others;
            continue;
        };
        let end = start + title.len();
        let path = &tag.name[..end];
        // They follow each other, since all are sorted.
        let count = rest.partition_point(|tag| is_in(&tag.name, path));
        let (inside, others) = rest.split_at(count);
        branches.push(Branch::Folder {
            path,
            title,
            branches: level(inside, end + 1, number + 1),
        });
        rest = others;
    }
    branches
}

/// The names of the tags that are selected, or in a folder that is. In the order of the tree, and none twice.
pub(crate) fn names<'a>(tags: &[&'a Tag], nodes: &[Node]) -> Vec<&'a str> {
    let (mut folders, mut selected) = (HashSet::new(), HashSet::new());
    for node in nodes {
        match node {
            Node::Folder(path) => folders.insert(path.as_str()),
            Node::Tag(name) => selected.insert(name.as_str()),
        };
    }
    let names = tags.iter().map(|tag| tag.name.as_str());
    let is_selected = |name: &&str| {
        let mut above = name.match_indices('/').map(|(end, _)| &name[..end]);
        selected.contains(name) || above.any(|path| folders.contains(path))
    };
    names.filter(is_selected).collect()
}

fn is_in(name: &str, folder: &str) -> bool {
    let rest = name.strip_prefix(folder);
    rest.is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tree_tests;
