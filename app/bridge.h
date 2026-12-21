#ifndef AIQUOTA_BRIDGE_H
#define AIQUOTA_BRIDGE_H

// Runs the AppKit menu bar app on the main thread; never returns.
void run_menu_bar(int port);

// Implemented in Go (//export). Caller must free() the returned C string.
char *aiquotaMenuTitle(void);
char *aiquotaMenuColorHex(void);

#endif
