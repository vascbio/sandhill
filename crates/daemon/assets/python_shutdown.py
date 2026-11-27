# ipykernel 6 and 7 can start closing their output sockets before the shutdown
# control request has finished its final flush and status message.
# https://github.com/ipython/ipykernel/issues/1569
def _sandhill_order_ipykernel_shutdown():
    import atexit
    import inspect
    import sys
    from threading import Event

    ipykernel = sys.modules.get("ipykernel")
    if not getattr(ipykernel, "__version__", "").startswith(("6.", "7.")):
        return
    from IPython import get_ipython

    kernel = getattr(get_ipython(), "kernel", None)
    handlers = getattr(kernel, "control_handlers", {})
    shutdown = handlers.get("shutdown_request")
    process_control = getattr(kernel, "process_control", None)
    if not (inspect.iscoroutinefunction(shutdown) and inspect.iscoroutinefunction(process_control)):
        return

    control_finished = Event()
    control_finished.set()

    async def request_shutdown(stream, identities, parent):
        control_finished.clear()
        return await shutdown(stream, identities, parent)

    async def finish_control(message):
        try:
            return await process_control(message)
        finally:
            # ipykernel handles one control request at a time.
            control_finished.set()

    handlers["shutdown_request"] = request_shutdown
    kernel.process_control = finish_control
    # Registered after ipykernel's output cleanup, so this runs first.
    # Only a pending shutdown request waits, and the wait is bounded.
    atexit.register(control_finished.wait, 15)


_sandhill_order_ipykernel_shutdown()
del _sandhill_order_ipykernel_shutdown
