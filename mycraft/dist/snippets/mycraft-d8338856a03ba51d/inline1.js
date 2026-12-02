
export function setupRightDragCapture() {
    const install = () => {
        const c = document.querySelector('canvas');
        if (c) {
            c.addEventListener('pointerdown', (e) => {
                if (e.button === 2) {
                    try { c.setPointerCapture(e.pointerId); } catch (err) {}
                }
            }, true);
            return;
        }
        // Bevy creates the canvas asynchronously — retry until it exists
        requestAnimationFrame(install);
    };
    install();
}
