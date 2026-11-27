import sys
network_attempts = []
def no_network(event, args):
    if event.startswith("socket.") and event not in ("socket.__new__", "socket.bind"):
        network_attempts.append((event, repr(args)[:200]))
        raise RuntimeError("Guide tried to use the network")
    if event in ("os.system", "os.exec", "os.posix_spawn", "subprocess.Popen"):
        # A downloader started outside Python would bypass its socket events.
        # Font and CPU discovery can query local system tools.
        executable = str(args[0]).rsplit("/", 1)[-1]
        cpu_query = event == "subprocess.Popen" and (executable, tuple(args[1])) in (
            ("sysctl", ("sysctl", "-n", "hw.physicalcpu")), ("lscpu", ("lscpu", "--parse=core")),
        )
        if not cpu_query and executable not in ("fc-list", "fc-match", "system_profiler"):
            network_attempts.append((event, repr(args)[:200]))
            raise RuntimeError("Guide tried to run an unexpected program")
sys.addaudithook(no_network)
