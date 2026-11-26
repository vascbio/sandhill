// Notebook output pages forward vertical wheel turns they cannot use.
// Installed in every frame, since a wheel does not bubble out of an iframe.
addEventListener("wheel", event => {
    if (!event.isTrusted || event.defaultPrevented || event.ctrlKey ||
        !event.deltaY || Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;

    const root = document.scrollingElement;
    const canMove = element => {
        let overflow = getComputedStyle(element).overflowY;
        if (element === root && overflow === "visible" && element !== document.body && document.body) {
            overflow = getComputedStyle(document.body).overflowY;
        }
        if (overflow !== "auto" && overflow !== "scroll" &&
            !(element === root && overflow === "visible")) return false;

        const end = element.scrollHeight - element.clientHeight;
        return end > 0 && (event.deltaY < 0 ? element.scrollTop > 0.5 : element.scrollTop < end - 0.5);
    };
    if (event.composedPath().some(element => element.nodeType === 1 && canMove(element)) ||
        (root && canMove(root))) return;

    const unit = event.deltaMode === 1 ? 40 : event.deltaMode === 2 ? innerHeight : 1;
    window.webkit.messageHandlers.sandhillOutputWheel.postMessage(String(event.deltaY * unit));
}, { passive: true });
