# Fixed command running in the foreground on Android. No input is executed.
[ "$(id -u)" = 0 ] || exit 1
iw=/system/bin/iw
[ -x "$iw" ] || iw=/vendor/bin/iw
[ -x "$iw" ] || exit 1
exec 8</sys/class/net/wlan0/ifindex || exit 1
/system/bin/flock -n 9 9<&8 || exit 1
state() { "$iw" dev wlan0 get power_save 2>/dev/null; }
case "$(state)" in
    "Power save: off") echo unchanged; exit 0 ;;
    "Power save: on") ;;
    *) exit 1 ;;
esac
# Do not change anything if the user returned while su was awaiting approval.
echo ready
read -r -t 3 request && [ "$request" = begin ] || exit 1
# A system policy may have changed while the PC was confirming entry.
# Never claim a change made by another owner.
case "$(state)" in
    "Power save: off") echo unchanged; exit 0 ;;
    "Power save: on") ;;
    *) exit 1 ;;
esac
restore() {
    trap - EXIT
    trap "" HUP INT TERM PIPE
    for delay in 0 0.1 0.3 1; do
        sleep "$delay"
        [ "$(state)" = "Power save: on" ] || "$iw" dev wlan0 set power_save on >/dev/null 2>&1
        if [ "$(state)" = "Power save: on" ]; then
            echo restored
            return
        fi
    done
    echo failed
    exit 1
}
trap restore EXIT
trap "exit 1" HUP INT TERM PIPE
"$iw" dev wlan0 set power_save off || exit 1
[ "$(state)" = "Power save: off" ] || exit 1
echo active
while read -r -t 3 request && [ "$request" = keep ]; do :; done
exit 0
