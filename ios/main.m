#import <UIKit/UIKit.h>

// Implemented by crates/rp-remote/src/lib.rs.  It starts the winit/eframe
// event loop, which calls UIApplicationMain on iOS.
extern int rp_remote_ios_main(void);

int main(int argc, char *argv[]) {
    @autoreleasepool {
        return rp_remote_ios_main();
    }
}
