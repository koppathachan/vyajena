## MODIFIED Requirements

### Requirement: Appearance choice
The Appearance screen SHALL offer Auto, Light and Dark. The Profile tab SHALL open it
from one row that shows the current theme and mode. Auto, the default, SHALL follow
the phone's light or dark setting; Light and Dark SHALL override it, and the
choice SHALL be kept on this device between runs.

#### Scenario: Choose Dark
- **WHEN** Alice picks Dark on the Appearance screen while her phone is in light mode
- **THEN** the app turns dark at once and is dark the next time it opens

#### Scenario: Auto follows the phone
- **WHEN** Alice has never chosen, and her phone switches to dark mode
- **THEN** the app is dark

#### Scenario: One row on the Profile tab
- **WHEN** Alice uses Calm and Dark and opens the Profile tab
- **THEN** it shows one Appearance row reading `Calm · Dark` and no theme or mode
  selector, and tapping the row opens the Appearance screen

### Requirement: Theme choice
The Appearance screen SHALL offer a Theme beside the Auto, Light and Dark choice: Arcade, the
default, and Calm. A theme SHALL set the look and the colours together; they
are never chosen separately. Arcade is the look the other requirements of this
change describe. Calm SHALL use straight square lines, no hard shadows,
nothing turned, offset or bobbing, monospace headings with no shadow, and its
own teal palette. Every theme SHALL have a light and a dark palette that meet
WCAG AA, and the Appearance choice (Auto, Light, Dark) SHALL pick between them.
The theme SHALL be kept on this device between runs. Under Calm the
requirements `Hand-drawn lines`, `Irregular boxes` and the float of
`Arcade motion` do not apply.

#### Scenario: Choose Calm
- **WHEN** Alice picks Calm on the Appearance screen
- **THEN** at once the app's lines are straight, nothing tilts or bobs, the
  headings are plain monospace and the accent is teal, and it is still Calm the
  next time the app opens

#### Scenario: Theme and appearance together
- **WHEN** Alice has picked Calm and Dark
- **THEN** the app uses Calm's dark palette
