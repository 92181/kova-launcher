use crate::gamepad::NavAction;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpatialGrid {
    pub total_items: usize,
    pub columns: usize,
    pub selected_index: usize,
}

impl SpatialGrid {
    pub fn new(total_items: usize, columns: usize) -> Self {
        Self {
            total_items,
            columns: columns.max(1),
            selected_index: 0,
        }
    }

    pub fn set_layout(&mut self, total_items: usize, columns: usize) {
        self.total_items = total_items;
        self.columns = columns.max(1);
        self.clamp();
    }

    pub fn clamp(&mut self) {
        if self.total_items == 0 {
            self.selected_index = 0;
        } else if self.selected_index >= self.total_items {
            self.selected_index = self.total_items - 1;
        }
    }

    pub fn selected(&self) -> Option<usize> {
        if self.total_items == 0 {
            None
        } else {
            Some(self.selected_index.min(self.total_items - 1))
        }
    }

    pub fn row_col(&self) -> (usize, usize) {
        let cols = self.columns.max(1);
        let idx = self.selected().unwrap_or(0);
        (idx / cols, idx % cols)
    }

    pub fn move_by(&mut self, action: NavAction) -> Option<usize> {
        if self.total_items == 0 {
            self.selected_index = 0;
            return None;
        }
        self.clamp();
        let cols = self.columns.max(1);
        let idx = self.selected_index;
        let row = idx / cols;
        let col = idx % cols;

        let next = match action {
            NavAction::Left => {
                if col > 0 {
                    idx - 1
                } else {
                    idx
                }
            }
            NavAction::Right => {
                if col + 1 < cols && idx + 1 < self.total_items {
                    idx + 1
                } else {
                    idx
                }
            }
            NavAction::Up => {
                if row > 0 {
                    idx - cols
                } else {
                    idx
                }
            }
            NavAction::Down => {
                let target = idx + cols;
                if target < self.total_items {
                    target
                } else {
                    // If next row exists but is partial, snap to last item in that row.
                    let next_row_start = (row + 1) * cols;
                    if next_row_start < self.total_items {
                        self.total_items - 1
                    } else {
                        idx
                    }
                }
            }
            _ => idx,
        };

        self.selected_index = next;
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spatial_grid_handles_empty_and_clamping() {
        let mut grid = SpatialGrid::new(0, 4);
        assert_eq!(grid.selected(), None);
        assert_eq!(grid.move_by(NavAction::Down), None);

        grid.set_layout(5, 3);
        assert_eq!(grid.selected(), Some(0));
        // Right across row 0
        assert_eq!(grid.move_by(NavAction::Right), Some(1));
        assert_eq!(grid.move_by(NavAction::Right), Some(2));
        // Clamps at row edge
        assert_eq!(grid.move_by(NavAction::Right), Some(2));
        // Down from (0,2) snaps to last item (index 4) in partial row 1
        assert_eq!(grid.move_by(NavAction::Down), Some(4));
        // Down at bottom row clamps
        assert_eq!(grid.move_by(NavAction::Down), Some(4));
        // Up from (1,1) goes to (0,1)
        assert_eq!(grid.move_by(NavAction::Up), Some(1));
        // Left clamps at col 0
        assert_eq!(grid.move_by(NavAction::Left), Some(0));
        assert_eq!(grid.move_by(NavAction::Left), Some(0));

        // Shrinking items clamps selection
        grid.selected_index = 4;
        grid.set_layout(2, 4);
        assert_eq!(grid.selected(), Some(1));
    }
}
