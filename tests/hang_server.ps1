# Dot-source this. Stops every thread of one psmux server, as a server that hangs.
# A healthy server writes its registry files again every 5 s, so only a hung one stays a left-over.
Add-Type -Namespace PsmuxTest -Name Hang -MemberDefinition '[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h);'
function Suspend-Server([int]$ServerPid) {
    $p = [Diagnostics.Process]::GetProcessById($ServerPid)
    if ([PsmuxTest.Hang]::NtSuspendProcess($p.Handle) -ne 0) { throw "could not stop server $ServerPid" }
}
