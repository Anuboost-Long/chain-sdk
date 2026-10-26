// The browser-view capability's Core Animation piece for
// crates/core/src/browser_view.rs — see
// agent-docs/capabilities/browser-view/research/MACOS.md.
//
// Cutouts: a mask on the view's own layer leaves the app's page visible
// through the view wherever an app panel is, while the rest of the view
// keeps drawing live. Hit testing is the Rust side's (ChainWebView).

import AppKit

/// Replaces the cutouts masked out of `view` (a WKWebView), each five
/// doubles in its own coordinates: x, y, width, height, corner radius
/// (already at most half the shorter side). None removes the mask. Main
/// thread.
@_cdecl("chain_view_set_cutouts")
public func chainViewSetCutouts(_ view: UnsafeMutableRawPointer, _ values: UnsafePointer<Double>?, _ count: Int) {
    let view = Unmanaged<NSView>.fromOpaque(view).takeUnretainedValue()
    guard let layer = view.layer else { return }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    defer { CATransaction.commit() }
    guard let values, count > 0, #available(macOS 13, *) else {
        layer.mask = nil
        return
    }
    let cutouts = CGMutablePath()
    for i in 0..<count {
        let v = values + i * 5
        cutouts.addRoundedRect(in: CGRect(x: v[0], y: v[1], width: v[2], height: v[3]), cornerWidth: v[4], cornerHeight: v[4])
    }
    let mask = layer.mask as? CAShapeLayer ?? CAShapeLayer()
    mask.frame = layer.bounds
    // Overlapping cutouts are one hole: their union (nonzero fill) comes off the view.
    mask.path = CGPath(rect: layer.bounds, transform: nil).subtracting(cutouts)
    layer.mask = mask
}
