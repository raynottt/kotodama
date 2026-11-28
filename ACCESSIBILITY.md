# Accessibility

KOTODAMA aims to make manga reading comfortable across different input methods, display sizes, and motion preferences. Accessibility work must preserve the reader's core principles: artwork remains the focus, controls stay predictable, and user preferences are respected.

## Current implementation notes

The current desktop application includes:

- keyboard navigation for page and spread movement;
- mouse and on-screen navigation controls;
- a `Reduce Motion` preference for a quieter interface;
- dark and light themes;
- Russian and English interface strings.

These features are not a formal accessibility certification. The project has not completed a comprehensive audit for WCAG, screen-reader compatibility, high-contrast modes, or every operating system and input device.

## Areas for continued validation

Contributions and testing should consider:

- keyboard-only access to library, reader, dialogs, and settings;
- visible focus states and logical focus order;
- meaningful labels for icon-only controls and status indicators;
- readable contrast in both Sumi and Washi themes;
- text scaling and high-DPI display behaviour;
- screen-reader announcements for loading, errors, progress, and confirmations;
- ensuring colour or animation is never the only way to communicate important state.

## Reporting an accessibility issue

Open an issue in the [KOTODAMA issue tracker](https://github.com/raynottt/kotodama/issues) and include the app version, operating system, affected screen, input method, and reproducible steps. Mention display scaling, theme, or assistive technology details where relevant.

Remove personal reading data, manga/archive names, usernames, local paths, and other private information from screenshots and logs.
