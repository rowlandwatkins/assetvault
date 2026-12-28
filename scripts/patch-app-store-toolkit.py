#!/usr/bin/env python3
"""Copy the window toolkit and replace its private AppKit calls.

    patch-app-store-toolkit.py <gpui_platform_macos source> <new directory>

App Review can reject apps that use private API. Every other build keeps the
original crate. A toolkit update that changes these lines stops here, so the
replacements are reviewed again rather than skipped.
"""
import re
import shutil
import sys
from pathlib import Path

CORNER = '''{{
                // Public since macOS 15.
                let known: Bool = msg_send![
                    class!(NSCursor),
                    respondsToSelector: sel!(frameResizeCursorFromPosition:inDirections:)
                ];
                if known == Bool::YES {{
                    msg_send![class!(NSCursor), frameResizeCursorFromPosition: {position}usize, inDirections: 3usize]
                }} else {{
                    msg_send![class!(NSCursor), resizeLeftRightCursor]
                }}
            }}'''
REPLACEMENTS = [
    # The next two overrides answer AppKit's private questions. Renamed, AppKit
    # never calls them: a title bar click may wait for a double click, and a
    # window may reopen on the current Space.
    ('sel!(_opaqueRectForWindowMoveWhenInTitlebar)', 'sel!(prismvaultOpaqueTitlebarRect)'),
    ('sel!(_windowRestorationOptions)', 'sel!(prismvaultRestorationOptions)'),
    ('respondsToSelector: sel!(_zoomFill:)', 'respondsToSelector: sel!(prismvaultZoomFill:)'),
    ('msg_send![window, _zoomFill: ptr::null_mut::<AnyObject>()]', 'msg_send![window, zoom: ptr::null_mut::<AnyObject>()]'),
    ('{\n                msg_send![class!(NSCursor), _windowResizeNorthWestSouthEastCursor]\n            }', CORNER.format(position=3)),
    ('{\n                msg_send![class!(NSCursor), _windowResizeNorthEastSouthWestCursor]\n            }', CORNER.format(position=9)),
]
PRIVATE = re.compile(r'sel!\(_\w|msg_send!\[[^\];]*[\s,]_[a-z]\w*[:\]]|\bCGS[A-Z]\w+\(|PrivateFrameworks')


def main():
    source, target = Path(sys.argv[1]), Path(sys.argv[2])
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(source, target)
    window = target / 'src/window.rs'
    text = window.read_text()
    for old, new in REPLACEMENTS:
        if text.count(old) != 1:
            sys.exit(f'Review needed: expected one {old!r}, found {text.count(old)}')
        text = text.replace(old, new)
    window.write_text(text)
    for path in target.rglob('*.rs'):
        code = '\n'.join(line for line in path.read_text().split('\n') if not line.lstrip().startswith('//'))
        found = PRIVATE.search(code)
        if found:
            sys.exit(f'Private API left in {path.relative_to(target)}: {found.group()}')


if __name__ == '__main__':
    main()
