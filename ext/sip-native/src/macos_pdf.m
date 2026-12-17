/**
 * [INPUT]: macOS AppKit (NSWindow, NSPrintInfo, NSPrintOperation), WebKit (WKWebView, WKWebViewConfiguration, WKNavigationDelegate), and Foundation
 * [OUTPUT]: C ABI helper sip_render_html_to_pdf(html_utf8, title_utf8, dest_path_utf8) returning NULL on success or heap-allocated error string freed by sip_free_cstr
 * [POS]: Native macOS offscreen HTML-to-A4-PDF renderer for ext/sip-native mirroring SubCast pdf.rs threading guarantees
 * [PROTOCOL]: Update this header on change, then check AGENTS.md
 */
#import <AppKit/AppKit.h>
#import <Foundation/Foundation.h>
#import <WebKit/WebKit.h>
#include <stdlib.h>
#include <string.h>

@interface SipPdfRenderer : NSObject <WKNavigationDelegate>
@property (nonatomic, strong) NSWindow *window;
@property (nonatomic, strong) WKWebView *webView;
@property (nonatomic, strong) NSPrintOperation *activeOp;
@property (nonatomic, copy) NSString *titleStr;
@property (nonatomic, copy) NSString *destPathStr;
@property (nonatomic, assign) dispatch_semaphore_t sem;
@property (nonatomic, assign) BOOL printStarted;
@property (nonatomic, assign) BOOL finished;
@property (nonatomic, assign) char *errorOut;
- (void)startWithHTML:(NSString *)html;
- (void)abortWithError:(NSString *)reason;
@end

@implementation SipPdfRenderer

- (void)finishWithError:(NSString *)errMsg {
    // Must execute strictly on main queue.
    if (self.finished) return;
    self.finished = YES;

    if (errMsg != nil && self.errorOut == NULL) {
        const char *utf8 = [errMsg UTF8String];
        self.errorOut = utf8 ? strdup(utf8) : strdup("PDF 导出失败");
    }

    self.activeOp = nil;
    if (self.webView) {
        self.webView.navigationDelegate = nil;
    }
    if (self.window) {
        [self.window setContentView:nil];
        [self.window orderOut:nil];
        [self.window close];
    }
    self.webView = nil;
    self.window = nil;

    if (self.sem) {
        dispatch_semaphore_signal(self.sem);
    }
}

- (void)abortWithError:(NSString *)reason {
    if ([NSThread isMainThread]) {
        [self finishWithError:reason];
    } else {
        dispatch_async(dispatch_get_main_queue(), ^{
            [self finishWithError:reason];
        });
    }
}

- (void)startWithHTML:(NSString *)html {
    WKWebViewConfiguration *cfg = [[WKWebViewConfiguration alloc] init];
    cfg.websiteDataStore = [WKWebsiteDataStore nonPersistentDataStore];
    if ([cfg respondsToSelector:@selector(defaultWebpagePreferences)]) {
        cfg.defaultWebpagePreferences.allowsContentJavaScript = NO;
    }

    NSRect frame = NSMakeRect(0, 0, 595.28, 841.89);
    NSWindow *win = [[NSWindow alloc] initWithContentRect:frame
                                                styleMask:NSWindowStyleMaskBorderless
                                                  backing:NSBackingStoreBuffered
                                                    defer:NO];
    [win setReleasedWhenClosed:NO];

    WKWebView *wv = [[WKWebView alloc] initWithFrame:frame configuration:cfg];
    wv.navigationDelegate = self;
    [win setContentView:wv];

    self.window = win;
    self.webView = wv;
    [wv loadHTMLString:(html ?: @"") baseURL:nil];
}

- (void)startPrint {
    if (self.finished || self.printStarted || !self.webView || !self.window) return;
    self.printStarted = YES;

    NSPrintInfo *info = [[NSPrintInfo alloc] initWithDictionary:@{}];
    [info setJobDisposition:NSPrintSaveJob];
    NSURL *destURL = [NSURL fileURLWithPath:self.destPathStr];
    if (destURL) {
        [[info dictionary] setObject:destURL forKey:NSPrintJobSavingURL];
    }
    [info setPaperSize:NSMakeSize(595.28, 841.89)];
    [info setTopMargin:44.0];
    [info setBottomMargin:44.0];
    [info setLeftMargin:44.0];
    [info setRightMargin:44.0];
    [info setHorizontalPagination:NSPrintingPaginationModeFit];
    [info setVerticalPagination:NSPrintingPaginationModeAutomatic];
    [info setHorizontallyCentered:NO];
    [info setVerticallyCentered:NO];
    [info setScalingFactor:1.0];

    NSPrintOperation *op = [self.webView printOperationWithPrintInfo:info];
    [op setShowsPrintPanel:NO];
    [op setShowsProgressPanel:NO];
    if (self.titleStr.length > 0) {
        [op setJobTitle:self.titleStr];
    }
    self.activeOp = op;

    [op runOperationModalForWindow:self.window
                          delegate:self
                    didRunSelector:@selector(printOperationDidRun:success:contextInfo:)
                       contextInfo:NULL];
}

// AppKit may invoke didRunSelector on a private background thread: forward to main queue before touching UI state.
- (void)printOperationDidRun:(NSPrintOperation *)op success:(BOOL)success contextInfo:(void *)contextInfo {
    (void)op;
    (void)contextInfo;
    dispatch_async(dispatch_get_main_queue(), ^{
        if (success) {
            [self finishWithError:nil];
        } else {
            [self finishWithError:@"系统打印引擎生成 PDF 失败"];
        }
    });
}

- (void)webView:(WKWebView *)webView didFinishNavigation:(WKNavigation *)navigation {
    (void)webView;
    (void)navigation;
    [self startPrint];
}

- (void)webView:(WKWebView *)webView didFailNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    (void)webView;
    (void)navigation;
    [self finishWithError:(error.localizedDescription ?: @"HTML 渲染失败")];
}

- (void)webView:(WKWebView *)webView didFailProvisionalNavigation:(WKNavigation *)navigation withError:(NSError *)error {
    (void)webView;
    (void)navigation;
    [self finishWithError:(error.localizedDescription ?: @"HTML 加载失败")];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView *)webView {
    (void)webView;
    [self finishWithError:@"PDF 排版进程意外退出"];
}

@end

char *sip_render_html_to_pdf(const char *html_utf8, const char *title_utf8, const char *dest_path_utf8) {
    if ([NSThread isMainThread]) {
        return strdup("PDF 渲染不能在主线程同步阻塞调用");
    }
    if (!html_utf8 || !dest_path_utf8) {
        return strdup("缺少 HTML 内容或导出路径");
    }

    NSString *html = [NSString stringWithUTF8String:html_utf8];
    NSString *title = title_utf8 ? [NSString stringWithUTF8String:title_utf8] : @"导出";
    NSString *destPath = [NSString stringWithUTF8String:dest_path_utf8];
    if (!html || !destPath) {
        return strdup("无效的 UTF-8 内容或路径");
    }

    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    __block SipPdfRenderer *renderer = [[SipPdfRenderer alloc] init];
    renderer.titleStr = title ?: @"导出";
    renderer.destPathStr = destPath;
    renderer.sem = sem;

    dispatch_async(dispatch_get_main_queue(), ^{
        @autoreleasepool {
            [renderer startWithHTML:html];
        }
    });

    dispatch_time_t timeout = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(30 * NSEC_PER_SEC));
    long waitRes = dispatch_semaphore_wait(sem, timeout);
    if (waitRes != 0) {
        dispatch_sync(dispatch_get_main_queue(), ^{
            @autoreleasepool {
                [renderer abortWithError:@"导出 PDF 超时"];
            }
        });
    }

    char *err = renderer.errorOut;
    renderer = nil;
    return err;
}
