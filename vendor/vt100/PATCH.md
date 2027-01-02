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

Dim text (SGR 2) is a separate attribute in `attrs.rs`. SGR 22 clears bold and
dim together, so formatted output restates the one that stays. Recheck
`dim_and_bold_share_a_reset` before replacing this patch.

Underline color (SGR 58) is skipped with its parameters. Recheck
`underline_colour_does_not_change_the_text`.

Screen::scroll_region exposes the active grid's inclusive scrolling margins
so OSC 8 hyperlinks move with their text during partial scrolling. Recheck
`partial_scroll_preserves_fixed_links` when updating the terminal parser.
