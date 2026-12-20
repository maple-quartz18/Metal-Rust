//! Audited Core Animation and Metal drawable boundary.

use crate::ThreadBound;
use crate::foundation::Error;
use crate::metal::{Device, PixelFormat, Texture};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{msg_send, sel};
use objc2_core_foundation::CGSize;
use objc2_core_graphics::CGColorSpace;
use objc2_foundation::{NSObjectProtocol, NSThread};
use objc2_metal::MTLResidencySet;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, WindowHandle};

/// A read-only residency set owned and updated by a CAMetalLayer.
///
/// Unlike a device-created residency set, its allocation list must never be mutated.
pub struct LayerResidencySet {
    pub(crate) inner: Retained<AnyObject>,
    _thread_bound: ThreadBound,
}

impl LayerResidencySet {
    /// Retains an already acquired read-only layer residency set.
    ///
    /// # Safety
    /// The set must be live, originate from a CAMetalLayer on the same device,
    /// and the layer's device must not change until its GPU use completes. The
    /// caller must never modify this layer-owned set.
    #[doc(hidden)]
    #[must_use]
    pub unsafe fn from_mtl_layer_residency_set(set: &ProtocolObject<dyn MTLResidencySet>) -> Self {
        // SAFETY: the caller guarantees a live layer-owned residency set.
        let inner =
            unsafe { Retained::retain(std::ptr::from_ref(set).cast::<AnyObject>().cast_mut()) }
                .expect("live layer residency set");
        Self {
            inner,
            _thread_bound: ThreadBound::new(),
        }
    }

    /// Retains the current read-only residency set of a native layer.
    ///
    /// # Safety
    /// `layer` must be live, used on its owning thread, and retain its Metal device
    /// unchanged until every queue using the returned set has stopped using it.
    pub unsafe fn from_cametal_layer(layer: &CAMetalLayer) -> Result<Self, Error> {
        if !layer.respondsToSelector(sel!(residencySet)) {
            return Err(Error::unsupported(
                "CAMetalLayer.residencySet is unavailable",
            ));
        }
        // SAFETY: selector is checked; the SDK declares a nullable Objective-C object property.
        let inner: Option<Retained<AnyObject>> = unsafe { msg_send![layer, residencySet] };
        let inner = inner.ok_or_else(|| Error::unsupported("CAMetalLayer has no residency set"))?;
        Ok(Self {
            inner,
            _thread_bound: ThreadBound::new(),
        })
    }
}

/// An owned `CAMetalLayer`.
pub struct Layer {
    pub(super) inner: Retained<CAMetalLayer>,
    _thread_bound: ThreadBound,
}

/// An owned Core Graphics color space accepted by `CAMetalLayer`.
pub struct ColorSpace {
    inner: Retained<CGColorSpace>,
    _thread_bound: ThreadBound,
}

impl ColorSpace {
    /// Creates the platform device RGB color space.
    pub fn device_rgb() -> Result<Self, Error> {
        CGColorSpace::new_device_rgb()
            .map(|inner| Self {
                inner: inner.into(),
                _thread_bound: ThreadBound::new(),
            })
            .ok_or_else(|| Error::unsupported("Core Graphics could not create device RGB"))
    }
}

impl Layer {
    /// Creates a new Core Animation Metal layer.
    pub fn new() -> Result<Self, Error> {
        if !NSThread::isMainThread_class() {
            return Err(Error::invalid_argument(
                "CAMetalLayer must be created on the main thread",
            ));
        }
        Ok(Self {
            inner: CAMetalLayer::layer(),
            _thread_bound: ThreadBound::new(),
        })
    }

    /// Creates a layer associated with a specific Metal device.
    pub fn with_device(device: &Device) -> Result<Self, Error> {
        let layer = Self::new()?;
        layer.inner.setDevice(Some(&device.inner));
        Ok(layer)
    }

    /// Installs this layer as an AppKit view's backing layer.
    pub fn attach_to_window(&self, handle: WindowHandle<'_>) -> Result<(), Error> {
        let RawWindowHandle::AppKit(AppKitWindowHandle { ns_view, .. }) = handle.as_raw() else {
            return Err(Error::unsupported(
                "CAMetalLayer attachment requires an AppKit window handle",
            ));
        };
        // SAFETY: WindowHandle guarantees the non-null AppKit view is valid
        // throughout its borrowed lifetime, including this synchronous call.
        let view = unsafe { ns_view.cast::<AnyObject>().as_ref() };
        // SAFETY: Every Objective-C object implements respondsToSelector:.
        let supports_layer_backing: bool =
            unsafe { msg_send![view, respondsToSelector: sel!(setWantsLayer:)] };
        // SAFETY: Every Objective-C object implements respondsToSelector:.
        let supports_layer_assignment: bool =
            unsafe { msg_send![view, respondsToSelector: sel!(setLayer:)] };
        if !supports_layer_backing || !supports_layer_assignment {
            return Err(Error::unsupported(
                "the AppKit NSView cannot host a CAMetalLayer",
            ));
        }
        // SAFETY: The view and layer are live for this synchronous retained
        // assignment, and selector availability was checked above.
        unsafe {
            let _: () = msg_send![view, setLayer: &*self.inner];
            let _: () = msg_send![view, setWantsLayer: true];
        }
        Ok(())
    }

    /// Sets the Metal device used for drawable allocation.
    pub fn set_device(&self, device: Option<&Device>) {
        self.inner.setDevice(device.map(|device| &*device.inner));
    }

    /// Returns the layer's current device, if one has been selected.
    #[must_use]
    pub fn device(&self) -> Option<Device> {
        self.inner.device().map(Device::from_inner)
    }

    /// Sets the drawable pixel format.
    pub fn set_pixel_format(&self, pixel_format: PixelFormat) {
        self.inner.setPixelFormat(pixel_format.as_objc());
    }

    /// Returns the drawable pixel format, preserving unknown future values.
    #[must_use]
    pub fn pixel_format(&self) -> PixelFormat {
        PixelFormat::from_system_raw(self.inner.pixelFormat().0)
    }

    /// Returns whether drawable textures are framebuffer-only.
    #[must_use]
    pub fn framebuffer_only(&self) -> bool {
        self.inner.framebufferOnly()
    }

    /// Sets whether drawable textures are framebuffer-only.
    pub fn set_framebuffer_only(&self, value: bool) {
        self.inner.setFramebufferOnly(value);
    }

    /// Returns the drawable dimensions.
    #[must_use]
    pub fn drawable_size(&self) -> (f64, f64) {
        let value = self.inner.drawableSize();
        (value.width, value.height)
    }

    /// Sets finite, non-negative drawable dimensions.
    pub fn set_drawable_size(&self, width: f64, height: f64) -> Result<(), Error> {
        if !width.is_finite() || !height.is_finite() || width < 0.0 || height < 0.0 {
            return Err(Error::invalid_argument(
                "drawable width and height must be finite and non-negative",
            ));
        }
        self.inner.setDrawableSize(CGSize::new(width, height));
        Ok(())
    }

    /// Returns the maximum number of drawable objects.
    #[must_use]
    pub fn maximum_drawable_count(&self) -> usize {
        self.inner.maximumDrawableCount()
    }

    /// Sets the maximum drawable count accepted by Core Animation.
    pub fn set_maximum_drawable_count(&self, count: usize) -> Result<(), Error> {
        if !(2..=3).contains(&count) {
            return Err(Error::invalid_argument(
                "maximum drawable count must be either 2 or 3",
            ));
        }
        self.inner.setMaximumDrawableCount(count);
        Ok(())
    }

    /// Returns whether presentation synchronizes with the display.
    #[must_use]
    pub fn display_sync_enabled(&self) -> bool {
        self.inner.displaySyncEnabled()
    }

    /// Sets whether presentation synchronizes with the display.
    pub fn set_display_sync_enabled(&self, value: bool) {
        self.inner.setDisplaySyncEnabled(value);
    }

    /// Returns the current color space.
    #[must_use]
    pub fn color_space(&self) -> Option<ColorSpace> {
        self.inner.colorspace().map(|inner| ColorSpace {
            inner,
            _thread_bound: ThreadBound::new(),
        })
    }

    /// Sets or clears the drawable color space.
    pub fn set_color_space(&self, value: Option<&ColorSpace>) {
        self.inner.setColorspace(value.map(|value| &*value.inner));
    }

    /// Returns whether `nextDrawable` is allowed to time out.
    #[must_use]
    pub fn allows_next_drawable_timeout(&self) -> bool {
        self.inner.allowsNextDrawableTimeout()
    }

    /// Sets whether `nextDrawable` is allowed to time out.
    pub fn set_allows_next_drawable_timeout(&self, value: bool) {
        self.inner.setAllowsNextDrawableTimeout(value);
    }

    /// Returns whether drawable content uses extended dynamic range.
    #[must_use]
    pub fn wants_extended_dynamic_range_content(&self) -> bool {
        self.inner.wantsExtendedDynamicRangeContent()
    }

    /// Sets whether drawable content uses extended dynamic range.
    pub fn set_wants_extended_dynamic_range_content(&self, value: bool) {
        self.inner.setWantsExtendedDynamicRangeContent(value);
    }

    /// Returns the layer's read-only, automatically updated residency set.
    pub fn residency_set(&self) -> Result<LayerResidencySet, Error> {
        // SAFETY: this wrapper retains the layer and enforces its thread-bound contract.
        unsafe { LayerResidencySet::from_cametal_layer(&self.inner) }
    }

    /// Returns the next drawable, if the layer can currently provide one.
    pub fn next_drawable(&self) -> Result<Drawable, Error> {
        self.inner
            .nextDrawable()
            .map(Drawable::new)
            .ok_or_else(|| Error::unsupported("Core Animation could not provide a drawable"))
    }
}

/// An owned drawable obtained from a `CAMetalLayer`.
pub struct Drawable {
    pub(crate) inner: Retained<ProtocolObject<dyn CAMetalDrawable>>,
    _thread_bound: ThreadBound,
}

impl Drawable {
    /// Retains a native layer drawable for coordinated backend presentation.
    ///
    /// # Safety
    /// The drawable must be live and have exactly one presentation owner. The
    /// caller must ensure native access is permitted on the current thread,
    /// preserve Core Animation transaction requirements, coordinate GPU work,
    /// and never present or signal it more than once. The returned wrapper must
    /// remain on the thread where it was constructed.
    pub unsafe fn from_cametal_drawable(drawable: &ProtocolObject<dyn CAMetalDrawable>) -> Self {
        // SAFETY: the caller provides a live Objective-C drawable.
        let inner = unsafe { Retained::retain(std::ptr::from_ref(drawable).cast_mut()) }
            .expect("live drawable");
        Self::new(inner)
    }

    pub(crate) const fn new(inner: Retained<ProtocolObject<dyn CAMetalDrawable>>) -> Self {
        Self {
            inner,
            _thread_bound: ThreadBound::new(),
        }
    }

    /// Returns a borrowed reference to the underlying Core Animation Metal drawable.
    ///
    /// This escape hatch exposes the Objective-C presentation methods and is
    /// not exposed by the safe `metal-rust` facade. `wgpu-hal 29` does not
    /// provide a public constructor for importing a drawable as its
    /// `SurfaceTexture`; use `texture()` only when importing the texture is
    /// sufficient and keep frame presentation under the drawable owner.
    #[doc(hidden)]
    #[must_use]
    ///
    /// # Safety
    ///
    /// The caller must keep the drawable within the lifetime of the frame
    /// acquired from its layer, preserve the wrapper's thread-bound contract,
    /// and ensure presentation occurs through one coordinated owner at most
    /// once. Coordinate direct `present()` calls with any command buffer that
    /// schedules presentation; do not schedule a second or late presentation
    /// after the drawable has already been presented or released. Any HAL work
    /// using `texture()` must complete before the drawable is presented or
    /// returned to the layer.
    pub unsafe fn as_cametal_drawable(&self) -> &ProtocolObject<dyn CAMetalDrawable> {
        &self.inner
    }

    /// Returns the texture backing this drawable.
    #[must_use]
    pub fn texture(&self) -> Texture {
        Texture::new(self.inner.texture())
    }
}
