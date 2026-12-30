# The settings window's toolkit: one page, three ways

Open question 5 of `native-host-language.md`: which toolkit draws the on-demand settings
window of a Rust Cadent. This is evidence for that choice, not the window. Only the General
page was built, three times, each as a small program of its own that is started on demand and
gone when closed, which is the arrangement the research note recommends (option A of its §3).

Measured on beast: Windows 11 Pro 26100, i9-13900KS, RTX 4090, one 3840-pixel display at
200%. Nothing here was measured on macOS or Linux.

## Recommendation

**`slint`, drawn in software.** It is the only one of the three that is cheap while open:
11 MiB, against 105 MiB for `egui` and 70 MiB across seven processes for a webview. It opens
in a twentieth of a second, its controls reach a screen reader with names and states, and it
is the candidate whose Linux figure is already known to be small (22 MiB in the research
note).

It is not free of work. Two things would have to be built before it ships:

- **A contrast theme.** Its stock widgets keep their own colours whatever palette the page
  is given: in the contrast capture below the switches stay blue and the buttons keep faint
  borders. The controls Cadent uses (button, switch, drop-down) would need drawing in
  Cadent's own colours. Today's Qt app has the same job and does it in a stylesheet.
- **The gaps in what a screen reader is told** (below): no grouping, and descriptions that
  this pass could not confirm.

If that work proves too large, the fallback is the webview on Windows and macOS, where the
system supplies it, and it would mean two UIs, because the research note rules a webview out
on Linux on packaging grounds. `egui` is not a fallback: it costs ten times the memory and
has no stock switch or labelled drop-down.

## The three candidates

| | `slint` 1.19.1, software renderer | `egui` 0.38.1 (`eframe`, its default GPU renderer) | System webview (`wry` 0.55.1, WebView2) |
|---|---|---|---|
| Why it is here | The research note's pick: software-drawn, with accessibility | The common Rust toolkit; GPU-drawn; accessibility through AccessKit | Answers the note's open question 4: what a webview holds on Windows |
| Source | `rust/settings-eval/slint` | `rust/settings-eval/egui` | `rust/settings-eval/webview` |
| Lines to build the page | 206 of markup, 30 of Rust | 326 of Rust | 78 of HTML and CSS, 52 of Rust |

## Measured

`rust/settings-eval/eval.ps1` opens each page in each palette, one at a time, waits five
seconds, and reads the process tree. Each row is the three palettes; they agree to within
4 MiB.

| | `slint`, software | `egui` | Webview |
|---|---|---|---|
| Processes while open | 1 | 1 | 7 |
| Private working set | **10.6 MiB** | 105 MiB | 70 to 74 MiB |
| Working set | 29 MiB | 166 MiB | 334 to 340 MiB |
| Committed | **11.4 MiB** | 393 to 394 MiB | 201 to 204 MiB |
| After a screen reader's client reads the tree | +0.2 MiB | +0.3 MiB | +2 MiB, +9 MiB committed |
| After close | nothing: the process is gone | nothing | nothing; all seven are gone |
| Start to a window on screen | 0.04 to 0.05 s (0.30 s the first time) | 0.45 to 0.79 s | 0.05 s to the frame (0.17 s the first time); the page paints after that and was not timed |
| Size it adds | 14.0 MiB | 14.1 MiB | 0.8 MiB, and WebView2, which Windows 11 ships |
| Took the focus when opened while a system dialog had it | no | no | no |

The resident process is 2 MiB (rust/README.md). So a settings window in `slint` multiplies
Cadent's memory by six while it is open; in a webview by thirty-five; in `egui` by fifty.

## What a screen reader is told

Read with a UI Automation client (`System.Windows.Automation`, the control view), not with
Narrator. The trees are in `settings-toolkit/*-uia.txt`.

| | `slint` | `egui` | Webview |
|---|---|---|---|
| Buttons | Named, invokable | Named, invokable | Named, invokable |
| Switches | Named, with on and off; **not reported as focusable** | Named, with on and off, focusable, but only because the page's own switch widget says so | Named, with on and off, focusable |
| Drop-downs | Named, with value, expand and collapse | **Unnamed** unless the visible label is repeated beside each one | Named, with value, expand and collapse |
| Text | Plain text | Every line of text also claims to be invokable | Plain text |
| Structure | Flat: 29 elements under the window | Flat: 29 elements in one pane | A document with three named groups, one for each card |
| The level meter | An empty custom element, which should be hidden | Not exposed | Hidden, as asked |

Not checked, in any of the three:

- **Descriptions.** Each control was given its row's second line as its description. The
  client used here reads the older help-text property, and none of the three puts it there.
  Whether Narrator reads the description needs Narrator, or a client that reads the newer
  property.
- **Heading levels**, for the same reason.
- **Keyboard use.** Nothing was typed. `slint`'s switch not being reported as focusable may
  be a reporting gap or a real one, and is the first thing to try by hand.

## Themes

Each program takes `light`, `dark` or `contrast` on its command line and uses Cadent's own
colours for the first two. `contrast` is a black, white and yellow palette applied by the
page. It is **not** a Windows contrast theme: switching the machine to one was outside what
this pass was allowed to change. So the contrast captures show what each toolkit does when
handed such a palette, and say nothing about whether it notices Windows' setting by itself.
A webview does notice (`forced-colors`); the other two would have to be told by the host.

| | Dark | Light | Contrast palette |
|---|---|---|---|
| `slint` | ![slint, dark](settings-toolkit/slint-dark.png) | ![slint, light](settings-toolkit/slint-light.png) | ![slint, contrast](settings-toolkit/slint-contrast.png) |
| `egui` | ![egui, dark](settings-toolkit/egui-dark.png) | ![egui, light](settings-toolkit/egui-light.png) | ![egui, contrast](settings-toolkit/egui-contrast.png) |
| Webview | ![webview, dark](settings-toolkit/webview-dark.png) | ![webview, light](settings-toolkit/webview-light.png) | ![webview, contrast](settings-toolkit/webview-contrast.png) |

What the captures show:

- **`slint`** is the closest to today's window without trying. Its switch is the system's
  blue, not Cadent's violet, and under the contrast palette its stock widgets do not change.
- **`egui`** draws in its own font and its own idiom. The switch on this page had to be
  written; `egui` has none.
- **The webview** is ordinary HTML and CSS, so it looks like whatever it is styled as, and
  the contrast palette reaches every control.

## How to repeat it

```powershell
cd rust\settings-eval\slint;   cargo build --release
cd ..\egui;                    cargo build --release
cd ..\webview;                 cargo build --release
..\eval.ps1 -Bin <target>\release -Out <folder>
```

Each package stands alone, outside the main crate, so none of this is built with Cadent.
The captures are taken with `PrintWindow`, which reads a window's own pixels wherever it is
in the stack, so the script takes no focus and sends no input.

## What this does not settle

- macOS and Linux. The research note has `slint` in software at 22 MiB and `egui` at
  162 MiB on Linux; a webview there is 325 to 345 MiB and ruled out on packaging.
- More than one page. The overrides table, the model picker with its download progress, and
  the chord recorder are the pages that will strain a toolkit, and none was built.
- Whether a `slint` window reads well enough as Cadent's. That is for Mike's eye, and the
  captures are here for it.
