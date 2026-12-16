## ADDED Requirements

### Requirement: Video playback audio session is scoped to the viewer
The full-screen video player SHALL apply the iOS playback audio session before the
clip's first playback — waiting for the session setup to complete, not merely for
the player to finish initializing — so that a clip which initializes quickly (such
as a cached clip) cannot begin playing before the playback category takes effect
and therefore start muted. When the viewer closes it SHALL deactivate the session
and notify other apps, so that audio the player interrupted (music, a podcast) can
resume and the shared audio session used by other features is not left on the
playback category. This is iOS-only and best-effort: a session failure never
blocks the clip from playing or the viewer from closing. The app enforces this.

#### Scenario: A cached clip does not open muted
- **WHEN** the user opens a cached clip that would initialize before the playback
  session is applied
- **THEN** playback does not begin until the playback session is in effect, so the
  clip is audible rather than muted

#### Scenario: Other audio resumes when the viewer closes
- **WHEN** the user was playing music, watches a video and then closes the viewer
- **THEN** the player's session is deactivated with other apps notified, so the
  user's music can resume
