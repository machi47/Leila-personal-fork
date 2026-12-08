# r6-dev-9259a4c: development candidate on the 106-patch integrated head

Base: engine commit 070c33b (patches 0001-0106, tree 68f04360a4098fe02b9b28afc3e352e18d2d1402).
Apply these patches in order with `git am` onto a tree with 0001-0106 applied. Engine head: 9259a4c.

Contents:
- Frame generation work carried forward from r6-base84 (snapshot pool, letterbox, real camera to PrepareV2).
- FSR UI layer: the title's interface composite is replayed into a premultiplied UI texture and registered with the
  FidelityFX swap chain (RegisterUiResource); the back buffer shows the HUD-less colour. LEILA_FG_UI_LAYER=0 disables.
- LEILA_FG_DEBUG_CHECK=1: AMD's frame generation debug checker with its messages logged.

Measurements and next actions: engineering/R6-STATE.json.
