MuxRoost uses the MIT-licensed vt100 0.15.2 source from crates.io. The local
manifest omits upstream development dependencies. The resize fix is in
`Row::resize`. Shrinking uses the existing `Row::truncate` cleanup so a wide
glyph cannot retain a missing continuation at the right edge. Recheck
`shrink_across_wide_character_then_erase_last_cell` before returning to a
registry release.
The deprecated u8::max_value() in screen.rs is also replaced with u8::MAX.

Character insertion and downward row shifts clamp counts to the affected
region and rotate existing storage. Test oversized counts and both edges
of wide characters before replacing this patch.
