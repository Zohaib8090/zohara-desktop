#!/bin/sh
# Test only, in the test VM: a password service of its own for the lock screen, which knows one made-up password
# (lock-test-token). `lock-test-pam.sh on` installs it, `off` removes it. No real account password is involved.
# A second word names another service: `lock-test-pam.sh on polkit-1` for the administrator password dialog.
set -e
service=${2:-zohara-lock}
saved=/etc/$service-pam.saved
[ "$service" != zohara-lock ] || saved=/etc/zohara-lock-pam.saved
aside=/etc/zohara-test-rules
case "$1" in
on)
    install -m644 /tmp/wmtest/lock-test-token /etc/zohara-lock-test-token
    printf '#!/bin/sh\n# the password arrives on standard input, ended by a zero byte\n[ "$(tr -d "\\000")" = "$(cat /etc/zohara-lock-test-token)" ]\n' > /usr/local/bin/zohara-lock-test-check
    chmod 755 /usr/local/bin/zohara-lock-test-check
    [ ! -e "/etc/pam.d/$service" ] || [ -e "$saved" ] || cp "/etc/pam.d/$service" "$saved"
    printf '#%%PAM-1.0\n# TEST ONLY\nauth required pam_exec.so expose_authtok quiet /usr/local/bin/zohara-lock-test-check\n' > "/etc/pam.d/$service"
    # polkit's helper asks about the account too
    # polkit's helper asks about the account too, and pkexec opens a session
    [ "$service" = zohara-lock ] || printf 'account required pam_permit.so\nsession required pam_permit.so\n' >> "/etc/pam.d/$service"
    # the test VM lets its user do everything without a question: that rule stands aside meanwhile
    if [ "$service" = polkit-1 ]; then
        mkdir -p "$aside"
        for rule in /etc/polkit-1/rules.d/*.rules; do
            if [ -e "$rule" ] && grep -q '"tester"' "$rule"; then mv "$rule" "$aside/"; fi
        done
        sleep 1   # polkit reads its rules again by itself
    fi
    ;;
off)
    rm -f "/etc/pam.d/$service" /etc/zohara-lock-test-token /usr/local/bin/zohara-lock-test-check
    [ ! -e "$saved" ] || mv "$saved" "/etc/pam.d/$service"
    if [ "$service" = polkit-1 ] && [ -d "$aside" ]; then
        for rule in "$aside"/*.rules; do [ ! -e "$rule" ] || mv "$rule" /etc/polkit-1/rules.d/; done
        rmdir "$aside"
    fi
    ;;
esac
