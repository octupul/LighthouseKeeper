using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Threading;

namespace WebcamWake
{
    internal sealed class CameraDevice
    {
        public string Name { get; set; }
        public string Id { get; set; }
        public override string ToString() { return Name; }
    }

    internal sealed class CameraCapture : ISampleGrabberCB
    {
        private readonly string deviceId;
        private readonly MotionDetector detector;
        private readonly object sampleLock = new object();
        private readonly ManualResetEvent stop = new ManualResetEvent(false);
        private readonly object stopLock = new object();
        private bool finished;
        private Thread thread;
        private byte[] pixels;
        private readonly byte[] grayscale = new byte[64 * 48];
        private int width, height, stride;
        private long nextSample, ignoreUntil, latestMotion, frameCount;
        private double changedPercent;
        private Exception callbackError;
        public event Action<string> Started;
        public event Action<Exception> Stopped;
        public long FrameCount { get { return Interlocked.Read(ref frameCount); } }
        public double ChangedPercent { get { lock (sampleLock) return changedPercent; } }
        public static double Now { get { return Stopwatch.GetTimestamp() / (double)Stopwatch.Frequency; } }

        public CameraCapture(string id, double threshold)
        {
            deviceId = id;
            detector = new MotionDetector(threshold);
        }

        public static List<CameraDevice> Devices()
        {
            var result = new List<CameraDevice>();
            object enumeratorObject = null;
            IEnumMoniker enumerator = null;
            try
            {
                enumeratorObject = Activator.CreateInstance(Type.GetTypeFromCLSID(Ds.DeviceEnumerator));
                var deviceEnumerator = (ICreateDevEnum)enumeratorObject;
                Guid category = Ds.VideoInputCategory;
                int hr = deviceEnumerator.CreateClassEnumerator(ref category, out enumerator, 0);
                Ds.Check(hr);
                if (hr == 1 || enumerator == null) return result;
                var monikers = new IMoniker[1];
                while (enumerator.Next(1, monikers, IntPtr.Zero) == 0)
                {
                    IMoniker moniker = monikers[0];
                    object bag = null;
                    try
                    {
                        string id;
                        moniker.GetDisplayName(null, null, out id);
                        Guid iid = typeof(IPropertyBag).GUID;
                        moniker.BindToStorage(null, null, ref iid, out bag);
                        object name;
                        Ds.Check(((IPropertyBag)bag).Read("FriendlyName", out name, IntPtr.Zero));
                        result.Add(new CameraDevice { Id = id, Name = Convert.ToString(name) });
                    }
                    finally
                    {
                        Ds.Release(bag);
                        Ds.Release(moniker);
                    }
                }
                return result;
            }
            finally
            {
                Ds.Release(enumerator);
                Ds.Release(enumeratorObject);
            }
        }

        public void Start()
        {
            if (thread != null) throw new InvalidOperationException("Camera already started.");
            thread = new Thread(Run) { IsBackground = true, Name = "Webcam capture" };
            thread.SetApartmentState(ApartmentState.MTA);
            thread.Start();
        }

        public void RequestStop()
        {
            lock (stopLock) { if (!finished) stop.Set(); }
        }
        public bool WaitForStop(int milliseconds) { return thread == null || thread.Join(milliseconds); }
        public long TakeMotion() { return Interlocked.Exchange(ref latestMotion, 0); }

        public void Rebaseline(double seconds)
        {
            lock (sampleLock)
            {
                ignoreUntil = Stopwatch.GetTimestamp() + (long)(seconds * Stopwatch.Frequency);
                detector.Reset();
                changedPercent = 0;
                Interlocked.Exchange(ref latestMotion, 0);
            }
        }

        private void Run()
        {
            object graphObject = null, builderObject = null, source = null, grabberObject = null, sink = null;
            IMediaControl control = null;
            ISampleGrabber grabber = null;
            Exception failure = null;
            try
            {
                graphObject = Activator.CreateInstance(Type.GetTypeFromCLSID(Ds.FilterGraph));
                builderObject = Activator.CreateInstance(Type.GetTypeFromCLSID(Ds.CaptureGraphBuilder));
                var graph = (IGraphBuilder)graphObject;
                var builder = (ICaptureGraphBuilder2)builderObject;
                Ds.Check(builder.SetFiltergraph(graph), "Create capture graph");

                IMoniker moniker = null;
                IBindCtx binding = null;
                try
                {
                    int eaten;
                    Ds.Check(Ds.CreateBindCtx(0, out binding), "Create camera binding context");
                    Ds.Check(Ds.MkParseDisplayName(binding, deviceId, out eaten, out moniker), "Find selected camera");
                    Guid iid = typeof(IBaseFilter).GUID;
                    moniker.BindToObject(binding, null, ref iid, out source);
                }
                finally { Ds.Release(moniker); Ds.Release(binding); }
                Ds.Check(graph.AddFilter((IBaseFilter)source, "Camera"), "Add camera to capture graph");

                grabberObject = Activator.CreateInstance(Type.GetTypeFromCLSID(Ds.SampleGrabber));
                grabber = (ISampleGrabber)grabberObject;
                var requested = new AMMediaType {
                    MajorType = Ds.MediaTypeVideo, SubType = Ds.MediaSubtypeRgb24,
                    FormatType = Ds.FormatVideoInfo
                };
                Ds.Check(grabber.SetMediaType(requested), "Request RGB24 camera frames");
                Ds.Check(graph.AddFilter((IBaseFilter)grabberObject, "Motion samples"), "Add motion sampling filter");
                sink = Activator.CreateInstance(Type.GetTypeFromCLSID(Ds.NullRenderer));
                Ds.Check(graph.AddFilter((IBaseFilter)sink, "No video output"), "Add camera output filter");
                Guid pinCategory = Ds.PinCategoryCapture;
                Guid mediaType = Ds.MediaTypeVideo;
                Ds.Check(builder.RenderStream(ref pinCategory, ref mediaType, source,
                    (IBaseFilter)grabberObject, (IBaseFilter)sink), "Connect camera stream");

                var connected = new AMMediaType();
                try
                {
                    Ds.Check(grabber.GetConnectedMediaType(connected), "Read connected camera format");
                    if (connected.FormatType != Ds.FormatVideoInfo || connected.FormatPtr == IntPtr.Zero ||
                        connected.FormatSize < Marshal.SizeOf(typeof(VideoInfoHeader)))
                        throw new InvalidOperationException("Camera did not provide a supported RGB video format.");
                    var info = (VideoInfoHeader)Marshal.PtrToStructure(connected.FormatPtr, typeof(VideoInfoHeader));
                    width = info.Bitmap.Width;
                    height = Math.Abs(info.Bitmap.Height);
                    if (width <= 0 || width > 16384 || height <= 0 || height > 16384 ||
                        info.Bitmap.BitCount != 24 || connected.SubType != Ds.MediaSubtypeRgb24)
                        throw new InvalidOperationException("Camera returned an unsupported image size or pixel format.");
                    stride = checked((width * 3 + 3) & ~3);
                    pixels = new byte[checked(stride * height)];
                }
                finally { Ds.FreeMediaType(connected); }

                Rebaseline(3);
                Ds.Check(grabber.SetOneShot(false));
                Ds.Check(grabber.SetBufferSamples(false));
                Ds.Check(grabber.SetCallback(this, 1));
                control = (IMediaControl)graphObject;
                Ds.Check(control.Run(), "Start camera stream");
                if (Started != null) Started(width + " x " + height);
                var events = (IMediaEvent)graphObject;
                double startedAt = Now;
                long priorFrames = 0;
                double lastFrameAt = Now;
                while (!stop.WaitOne(200))
                {
                    if (callbackError != null) throw new InvalidOperationException("Unable to process camera frames.", callbackError);
                    int code;
                    IntPtr p1, p2;
                    while (events.GetEvent(out code, out p1, out p2, 0) == 0)
                    {
                        events.FreeEventParams(code, p1, p2);
                        if (code == 3 || code == 0x1f)
                            throw new InvalidOperationException("Camera stream failed or the camera was disconnected.");
                    }
                    long currentFrames = FrameCount;
                    if (currentFrames != priorFrames)
                    {
                        priorFrames = currentFrames;
                        lastFrameAt = Now;
                    }
                    if (Now - Math.Max(startedAt, lastFrameAt) > 12)
                        throw new InvalidOperationException("No camera frames received for 12 seconds. Check camera privacy permissions and whether another app is using it.");
                }
            }
            catch (Exception ex) { failure = ex; }
            finally
            {
                try
                {
                    if (control != null) Ds.Check(control.Stop());
                    if (grabber != null) Ds.Check(grabber.SetCallback(null, 1));
                }
                catch (Exception ex) { if (failure == null) failure = ex; }
                Ds.Release(sink);
                Ds.Release(grabberObject);
                Ds.Release(source);
                Ds.Release(builderObject);
                Ds.Release(graphObject);
                lock (stopLock)
                {
                    finished = true;
                    stop.Dispose();
                }
                if (Stopped != null) Stopped(failure);
            }
        }

        public int SampleCB(double sampleTime, IntPtr sample) { return 0; }

        public int BufferCB(double sampleTime, IntPtr buffer, int length)
        {
            try
            {
                long now = Stopwatch.GetTimestamp();
                lock (sampleLock)
                {
                    if (now < nextSample) return 0;
                    nextSample = now + Stopwatch.Frequency / 5;
                    if (pixels == null || length < pixels.Length)
                        throw new InvalidOperationException("Camera returned an incomplete video frame.");
                    Marshal.Copy(buffer, pixels, 0, pixels.Length);
                    for (int y = 0; y < 48; y++)
                    {
                        int row = (y * height / 48) * stride;
                        for (int x = 0; x < 64; x++)
                        {
                            int p = row + (x * width / 64) * 3;
                            grayscale[y * 64 + x] = (byte)((pixels[p] * 29 +
                                pixels[p + 1] * 150 + pixels[p + 2] * 77) >> 8);
                        }
                    }
                    bool motion = detector.Process(grayscale);
                    changedPercent = detector.ChangedPercent;
                    Interlocked.Increment(ref frameCount);
                    if (now >= ignoreUntil && motion)
                        Interlocked.Exchange(ref latestMotion, now);
                }
            }
            catch (Exception ex) { callbackError = ex; }
            return 0;
        }
    }

    internal static class Ds
    {
        public static readonly Guid DeviceEnumerator = new Guid("62BE5D10-60EB-11D0-BD3B-00A0C911CE86");
        public static readonly Guid VideoInputCategory = new Guid("860BB310-5D01-11D0-BD3B-00A0C911CE86");
        public static readonly Guid FilterGraph = new Guid("E436EBB3-524F-11CE-9F53-0020AF0BA770");
        public static readonly Guid CaptureGraphBuilder = new Guid("BF87B6E1-8C27-11D0-B3F0-00AA003761C5");
        public static readonly Guid SampleGrabber = new Guid("C1F400A0-3F08-11D3-9F0B-006008039E37");
        public static readonly Guid NullRenderer = new Guid("C1F400A4-3F08-11D3-9F0B-006008039E37");
        public static readonly Guid PinCategoryCapture = new Guid("FB6C4281-0353-11D1-905F-0000C0CC16BA");
        public static readonly Guid MediaTypeVideo = new Guid("73646976-0000-0010-8000-00AA00389B71");
        public static readonly Guid MediaSubtypeRgb24 = new Guid("E436EB7D-524F-11CE-9F53-0020AF0BA770");
        public static readonly Guid FormatVideoInfo = new Guid("05589F80-C356-11CE-BF01-00AA0055595A");
        public static void Check(int hr) { Marshal.ThrowExceptionForHR(hr); }
        public static void Check(int hr, string operation)
        {
            if (hr < 0) throw new COMException(operation + ": " + Marshal.GetExceptionForHR(hr).Message, hr);
        }
        public static void Release(object value) { if (value != null && Marshal.IsComObject(value)) Marshal.ReleaseComObject(value); }
        public static void FreeMediaType(AMMediaType media)
        {
            if (media.FormatPtr != IntPtr.Zero) Marshal.FreeCoTaskMem(media.FormatPtr);
            if (media.Unknown != IntPtr.Zero) Marshal.Release(media.Unknown);
        }
        [DllImport("ole32.dll")]
        public static extern int CreateBindCtx(int reserved, out IBindCtx context);
        [DllImport("ole32.dll", CharSet = CharSet.Unicode)]
        public static extern int MkParseDisplayName(IBindCtx context, string name, out int eaten,
            [MarshalAs(UnmanagedType.Interface)] out IMoniker moniker);
    }

    [StructLayout(LayoutKind.Sequential)]
    internal sealed class AMMediaType
    {
        public Guid MajorType, SubType;
        [MarshalAs(UnmanagedType.Bool)] public bool FixedSizeSamples;
        [MarshalAs(UnmanagedType.Bool)] public bool TemporalCompression;
        public int SampleSize;
        public Guid FormatType;
        public IntPtr Unknown;
        public int FormatSize;
        public IntPtr FormatPtr;
    }
    [StructLayout(LayoutKind.Sequential)]
    internal struct DsRect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    internal struct BitmapInfoHeader
    {
        public int Size, Width, Height;
        public short Planes, BitCount;
        public int Compression, SizeImage, XPelsPerMeter, YPelsPerMeter, ClrUsed, ClrImportant;
    }
    [StructLayout(LayoutKind.Sequential)]
    internal struct VideoInfoHeader
    {
        public DsRect Source, Target;
        public int BitRate, BitErrorRate;
        public long AverageTimePerFrame;
        public BitmapInfoHeader Bitmap;
    }

    [ComImport, Guid("29840822-5B84-11D0-BD3B-00A0C911CE86"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface ICreateDevEnum
    {
        [PreserveSig] int CreateClassEnumerator(ref Guid category, out IEnumMoniker enumerator, int flags);
    }
    [ComImport, Guid("55272A00-42CB-11CE-8135-00AA004BB851"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IPropertyBag
    {
        [PreserveSig] int Read([MarshalAs(UnmanagedType.LPWStr)] string name,
            [MarshalAs(UnmanagedType.Struct)] out object value, IntPtr errorLog);
        [PreserveSig] int Write([MarshalAs(UnmanagedType.LPWStr)] string name,
            [MarshalAs(UnmanagedType.Struct)] ref object value);
    }
    [ComImport, Guid("56A86895-0AD4-11CE-B03A-0020AF0BA770"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IBaseFilter { }

    [ComImport, Guid("56A868A9-0AD4-11CE-B03A-0020AF0BA770"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface IGraphBuilder
    {
        [PreserveSig] int AddFilter(IBaseFilter filter, [MarshalAs(UnmanagedType.LPWStr)] string name);
        [PreserveSig] int RemoveFilter(IBaseFilter filter);
        [PreserveSig] int EnumFilters(out IntPtr enumerator);
        [PreserveSig] int FindFilterByName([MarshalAs(UnmanagedType.LPWStr)] string name, out IBaseFilter filter);
        [PreserveSig] int ConnectDirect(IntPtr output, IntPtr input, IntPtr mediaType);
        [PreserveSig] int Reconnect(IntPtr pin);
        [PreserveSig] int Disconnect(IntPtr pin);
        [PreserveSig] int SetDefaultSyncSource();
        [PreserveSig] int Connect(IntPtr output, IntPtr input);
        [PreserveSig] int Render(IntPtr output);
        [PreserveSig] int RenderFile([MarshalAs(UnmanagedType.LPWStr)] string file, [MarshalAs(UnmanagedType.LPWStr)] string playlist);
        [PreserveSig] int AddSourceFilter([MarshalAs(UnmanagedType.LPWStr)] string file, [MarshalAs(UnmanagedType.LPWStr)] string name, out IBaseFilter filter);
        [PreserveSig] int SetLogFile(IntPtr file);
        [PreserveSig] int Abort();
        [PreserveSig] int ShouldOperationContinue();
    }
    [ComImport, Guid("93E5A4E0-2D50-11D2-ABFA-00A0C9C6E38D"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface ICaptureGraphBuilder2
    {
        [PreserveSig] int SetFiltergraph(IGraphBuilder graph);
        [PreserveSig] int GetFiltergraph(out IGraphBuilder graph);
        [PreserveSig] int SetOutputFileName(ref Guid type, [MarshalAs(UnmanagedType.LPWStr)] string file, out IBaseFilter filter, out IntPtr sink);
        [PreserveSig] int FindInterface(ref Guid category, ref Guid type, IBaseFilter filter, ref Guid iid, out IntPtr result);
        [PreserveSig] int RenderStream(ref Guid category, ref Guid type,
            [MarshalAs(UnmanagedType.IUnknown)] object source, IBaseFilter compressor, IBaseFilter renderer);
        [PreserveSig] int ControlStream(ref Guid category, ref Guid type, IBaseFilter filter, IntPtr start, IntPtr stop, short startCookie, short stopCookie);
        [PreserveSig] int AllocCapFile([MarshalAs(UnmanagedType.LPWStr)] string file, long size);
        [PreserveSig] int CopyCaptureFile([MarshalAs(UnmanagedType.LPWStr)] string oldFile, [MarshalAs(UnmanagedType.LPWStr)] string newFile, int allowEscape, IntPtr callback);
        [PreserveSig] int FindPin([MarshalAs(UnmanagedType.IUnknown)] object source, int direction, ref Guid category, ref Guid type, bool unconnected, int index, out IntPtr pin);
    }
    [ComImport, Guid("6B652FFF-11FE-4FCE-92AD-0266B5D7C78F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    internal interface ISampleGrabber
    {
        [PreserveSig] int SetOneShot([MarshalAs(UnmanagedType.Bool)] bool oneShot);
        [PreserveSig] int SetMediaType([In, MarshalAs(UnmanagedType.LPStruct)] AMMediaType mediaType);
        [PreserveSig] int GetConnectedMediaType([Out, MarshalAs(UnmanagedType.LPStruct)] AMMediaType mediaType);
        [PreserveSig] int SetBufferSamples([MarshalAs(UnmanagedType.Bool)] bool buffer);
        [PreserveSig] int GetCurrentBuffer(ref int size, IntPtr buffer);
        [PreserveSig] int GetCurrentSample(out IntPtr sample);
        [PreserveSig] int SetCallback(ISampleGrabberCB callback, int method);
    }
    [ComVisible(true), Guid("0579154A-2B53-4994-B0D0-E773148EFF85"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    public interface ISampleGrabberCB
    {
        [PreserveSig] int SampleCB(double time, IntPtr sample);
        [PreserveSig] int BufferCB(double time, IntPtr buffer, int length);
    }
    [ComImport, Guid("56A868B1-0AD4-11CE-B03A-0020AF0BA770"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    internal interface IMediaControl
    {
        [PreserveSig] int Run();
        [PreserveSig] int Pause();
        [PreserveSig] int Stop();
        [PreserveSig] int GetState(int timeout, out int state);
        [PreserveSig] int RenderFile([MarshalAs(UnmanagedType.BStr)] string file);
        [PreserveSig] int AddSourceFilter([MarshalAs(UnmanagedType.BStr)] string file, [MarshalAs(UnmanagedType.IDispatch)] out object filter);
        [PreserveSig] int get_FilterCollection([MarshalAs(UnmanagedType.IDispatch)] out object collection);
        [PreserveSig] int get_RegFilterCollection([MarshalAs(UnmanagedType.IDispatch)] out object collection);
        [PreserveSig] int StopWhenReady();
    }
    [ComImport, Guid("56A868B6-0AD4-11CE-B03A-0020AF0BA770"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    internal interface IMediaEvent
    {
        [PreserveSig] int GetEventHandle(out IntPtr handle);
        [PreserveSig] int GetEvent(out int code, out IntPtr p1, out IntPtr p2, int timeout);
        [PreserveSig] int WaitForCompletion(int timeout, out int code);
        [PreserveSig] int CancelDefaultHandling(int code);
        [PreserveSig] int RestoreDefaultHandling(int code);
        [PreserveSig] int FreeEventParams(int code, IntPtr p1, IntPtr p2);
    }
}
