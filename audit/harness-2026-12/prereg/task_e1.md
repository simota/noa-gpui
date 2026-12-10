Bug report for noa-gpui-core (menus):

A right click opens a context menu at the pointer, and a menu kept inside the window can open under the pointer. The mouse moves a pixel or two before the button comes up, so the release chooses the row under it: a right click behaves like choosing the menu's first item.

Expected, as on macOS: releasing the press that opened a menu leaves the menu open when the pointer is still within 4 points (on either axis) of where that press went down. Only a press dragged more than 4 points onto a row and released there, or a new press in the menu, chooses on release. Clicking rows of an open menu keeps working as before.
