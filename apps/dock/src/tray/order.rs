//! The user's order of the tray icons on Muelle's own bar. Windows keeps its
//! own: nothing here is written to Explorer.

use super::Snapshot;

/// More icons than anyone keeps; the oldest absent ones go first.
const KEPT: usize = 128;

/// `icons` in the order in `saved`. The ones it does not name keep the place
/// Windows gives them, and the others fill the rest.
pub fn arrange<T: Clone>(icons: &[T], saved: &[u64], id: impl Fn(&T) -> u64) -> Vec<T> {
    let rank = |icon: &T| saved.iter().position(|&known| known == id(icon));
    let mut known: Vec<_> = icons.iter().filter(|icon| rank(icon).is_some()).collect();
    known.sort_by_key(|icon| rank(icon));
    let mut known = known.into_iter();
    icons
        .iter()
        .map(|icon| match rank(icon) {
            Some(_) => known.next().unwrap_or(icon).clone(),
            None => icon.clone(),
        })
        .collect()
}

/// `saved` once the icons on screen are in the order `shown`. The apps that
/// are closed stay behind the icon they followed, to come back there.
pub fn remember(saved: &[u64], shown: &[u64]) -> Vec<u64> {
    let mut order = shown.to_vec();
    let mut before = None;
    for &id in saved {
        if !order.contains(&id) {
            let at = before
                .and_then(|before| order.iter().position(|&other| other == before))
                .map_or(0, |at| at + 1);
            order.insert(at, id);
        }
        before = Some(id);
    }
    while order.len() > KEPT {
        let Some(absent) = order.iter().rposition(|id| !shown.contains(id)) else {
            break;
        };
        order.remove(absent);
    }
    order
}

impl Snapshot {
    /// Blank icons with these ids.
    #[cfg(test)]
    pub fn fixture(ids: &[u64]) -> Self {
        let image = std::sync::Arc::new(muelle_shell::icons::IconImage {
            width: 1,
            height: 1,
            bgra: vec![255; 4],
        });
        let icon = |&id: &u64| super::Icon {
            id,
            name: String::new(),
            image: image.clone(),
        };
        Self(std::sync::Arc::new(ids.iter().map(icon).collect()))
    }

    /// This snapshot in the user's order; itself if that changes nothing.
    pub fn arranged(self, saved: &[u64]) -> Self {
        if saved.is_empty() {
            return self;
        }
        let icons = arrange(self.icons(), saved, |icon| icon.id);
        if icons
            .iter()
            .map(|i| i.id)
            .eq(self.icons().iter().map(|i| i.id))
        {
            return self;
        }
        Self(std::sync::Arc::new(icons))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arranged(icons: &[u64], saved: &[u64]) -> Vec<u64> {
        arrange(icons, saved, |&id| id)
    }

    #[test]
    fn windows_order_stands_until_the_first_drag() {
        assert_eq!(arranged(&[3, 1, 2], &[]), [3, 1, 2]);
    }

    #[test]
    fn a_new_icon_keeps_the_place_windows_gives_it() {
        assert_eq!(arranged(&[1, 9, 2, 3], &[3, 2, 1]), [3, 9, 2, 1]);
    }

    #[test]
    fn a_closed_app_comes_back_to_its_place() {
        // 2 is closed while 3 is dragged before 1.
        let saved = remember(&[1, 2, 3], &[3, 1]);
        assert_eq!(saved, [3, 1, 2]);
        assert_eq!(arranged(&[1, 2, 3], &saved), [3, 1, 2]);
        // The first one is closed: nothing came before it.
        assert_eq!(remember(&[7, 1, 2], &[2, 1]), [7, 2, 1]);
    }

    #[test]
    fn the_saved_order_stays_bounded_and_never_forgets_a_shown_icon() {
        let old: Vec<u64> = (10..400).collect();
        let saved = remember(&old, &[1, 2]);
        assert_eq!(saved.len(), KEPT);
        assert!(saved.contains(&1) && saved.contains(&2));
    }
}
