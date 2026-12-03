// Snip: press Ctrl+Q, drag over any part of the screen, the image lands on the clipboard.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Microsoft.Win32;

static class N
{
    [DllImport("shcore.dll")] public static extern int SetProcessDpiAwareness(int v);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
    [DllImport("user32.dll")] public static extern bool AddClipboardFormatListener(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] public static extern bool ReleaseCapture();
    [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, int msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, int msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool GetKeyboardState(byte[] keys);
    [DllImport("user32.dll")] public static extern bool SetKeyboardState(byte[] keys);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] public static extern int ExtractIconEx(string file, int index, IntPtr[] large, IntPtr[] small, int n);
    [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] public static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] public static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] public static extern IntPtr SelectObject(IntPtr dc, IntPtr obj);
    [DllImport("gdi32.dll")] public static extern bool DeleteObject(IntPtr obj);
    [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; public PT(int x, int y) { X = x; Y = y; } }
    [StructLayout(LayoutKind.Sequential, Pack = 1)] public struct BLEND { public byte Op, Flags, Alpha, Format; }
    [DllImport("user32.dll")]
    public static extern bool UpdateLayeredWindow(IntPtr hwnd, IntPtr dst, ref PT pos, ref PT size, IntPtr src, ref PT srcPos, int key, ref BLEND blend, int flags);
}

static class Ui
{
    public static readonly Color Accent = Color.FromArgb(124, 140, 255);
    public static readonly Color Pill = Color.FromArgb(22, 23, 27);
    public static readonly Color Text = Color.FromArgb(242, 243, 245);
    public static readonly Color Muted = Color.FromArgb(154, 156, 165);
    public static readonly Color Edge = Color.FromArgb(48, 50, 58);
    public static float Scale = 1f;
    const string SettingsKey = @"Software\Snip";
    static string lang;
    public static string Forced; // --en: README images stay English whatever the setting
    // English unless the user picked Turkish (tray menu or --lang tr); stored in HKCU\Software\Snip
    public static string Lang
    {
        get
        {
            if (lang == null)
                using (RegistryKey k = Registry.CurrentUser.OpenSubKey(SettingsKey))
                    lang = (k == null ? null : k.GetValue("Lang") as string) == "tr" ? "tr" : "en";
            return lang;
        }
        set
        {
            lang = value == "tr" ? "tr" : "en";
            using (RegistryKey k = Registry.CurrentUser.CreateSubKey(SettingsKey)) k.SetValue("Lang", lang);
        }
    }
    static bool tr { get { return (Forced ?? Lang) == "tr"; } }
    static readonly Graphics measure = Graphics.FromImage(new Bitmap(1, 1));
    public static readonly StringFormat Typo = StringFormat.GenericTypographic;

    public static string T(string en, string trText) { return tr ? trText : en; }
    public static int Px(float v) { return (int)Math.Round(v * Scale); }
    public static Font Font(float size) { return new Font("Segoe UI", Px(size), GraphicsUnit.Pixel); }
    public static SizeF Measure(string s, Font f) { return measure.MeasureString(s, f, PointF.Empty, Typo); }

    public static void Smooth(Graphics g)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.PixelOffsetMode = PixelOffsetMode.HighQuality;
        g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
    }

    public static GraphicsPath Round(RectangleF r, float rad)
    {
        float d = rad * 2;
        GraphicsPath p = new GraphicsPath();
        p.AddArc(r.X, r.Y, d, d, 180, 90);
        p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        p.CloseFigure();
        return p;
    }

    public static void FillRound(Graphics g, RectangleF r, float rad, Color fill)
    {
        using (GraphicsPath p = Round(r, rad))
        using (SolidBrush b = new SolidBrush(fill)) g.FillPath(b, p);
    }

    public static void Copy(object data)
    {
        try { Clipboard.SetDataObject(data, true, 10, 50); } catch (ExternalException) { }
    }

    public static Bitmap Fit(Image img, int w, int h)
    {
        float k = Math.Min(1f, Math.Min((float)w / img.Width, (float)h / img.Height));
        Bitmap b = new Bitmap(Math.Max(1, (int)(img.Width * k)), Math.Max(1, (int)(img.Height * k)), PixelFormat.Format32bppPArgb);
        using (Graphics g = Graphics.FromImage(b))
        {
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.DrawImage(img, new Rectangle(0, 0, b.Width, b.Height));
        }
        return b;
    }

    public static string OneLine(string s, int max)
    {
        s = string.Join(" ", s.Split(new[] { ' ', '\t', '\r', '\n' }, StringSplitOptions.RemoveEmptyEntries));
        return s.Length > max ? s.Substring(0, max) + "…" : s;
    }
}

class Clip
{
    public string Text;
    public Bitmap Image, Thumb;
    public long Hash;
    public DateTime At = DateTime.Now;

    public static long HashOf(Bitmap b)
    {
        BitmapData d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        int[] px = new int[b.Width * b.Height];
        for (int y = 0; y < b.Height; y++) Marshal.Copy(d.Scan0 + y * d.Stride, px, y * b.Width, b.Width);
        b.UnlockBits(d);
        long h = unchecked((long)14695981039346656037UL) ^ b.Width ^ ((long)b.Height << 32);
        foreach (int p in px) h = unchecked((h ^ p) * 1099511628211L);
        return h;
    }
}

// Last 10 clipboard items, kept in memory only.
static class History
{
    public const int Max = 10;
    public static readonly List<Clip> Items = new List<Clip>();
    static uint ownSeq;
    static Timer settle;

    // One copy often fires several WM_CLIPBOARDUPDATEs (set, then flush). Read once, after they settle.
    public static void Changed()
    {
        if (settle == null)
        {
            settle = new Timer();
            settle.Interval = 120;
            settle.Tick += delegate { settle.Stop(); Capture(); };
        }
        settle.Stop();
        settle.Start();
    }

    public static void Capture()
    {
        if (N.GetClipboardSequenceNumber() == ownSeq) return; // our own re-copy
        try
        {
            if (Clipboard.ContainsText()) // Excel, Word and browsers add a picture next to the text
            {
                string t = Clipboard.GetText();
                if (t.Trim().Length > 0) Add(new Clip { Text = t });
            }
            else if (Clipboard.ContainsImage())
            {
                using (Image i = Clipboard.GetImage())
                    if (i != null) Add(new Clip { Image = new Bitmap(i) });
            }
        }
        catch (ExternalException) { }
    }

    public static void Add(Clip c)
    {
        if (c.Image != null)
        {
            c.Hash = Clip.HashOf(c.Image);
            Clip same = Items.Find(x => x.Image != null && x.Hash == c.Hash);
            if (same != null) { Items.Remove(same); same.At = DateTime.Now; c.Image.Dispose(); c = same; }
            else c.Thumb = Ui.Fit(c.Image, Ui.Px(56), Ui.Px(40));
        }
        else Items.RemoveAll(x => x.Text == c.Text);
        Items.Insert(0, c);
        while (Items.Count > Max)
        {
            Clip last = Items[Max];
            if (last.Image != null) { last.Image.Dispose(); last.Thumb.Dispose(); }
            Items.RemoveAt(Max);
        }
    }

    public static void Use(Clip c)
    {
        Items.Remove(c);
        Items.Insert(0, c);
        c.At = DateTime.Now;
        Ui.Copy(c.Image != null ? (object)c.Image : c.Text);
        ownSeq = N.GetClipboardSequenceNumber();
    }

    public static string Ago(DateTime t)
    {
        TimeSpan d = DateTime.Now - t;
        if (d.TotalMinutes < 1) return Ui.T("now", "şimdi");
        if (d.TotalHours < 1) return (int)d.TotalMinutes + Ui.T(" min", " dk");
        if (d.TotalDays < 1) return (int)d.TotalHours + Ui.T(" h", " sa");
        return (int)d.TotalDays + Ui.T(" d", " g");
    }
}

class Overlay : Form
{
    public static Overlay Current;
    readonly Bitmap shot, dim;
    readonly Rectangle primary, work;
    readonly Font hintFont = Ui.Font(15), badgeFont = Ui.Font(13), rowFont = Ui.Font(16), subFont = Ui.Font(13), headFont = new Font("Segoe UI Semibold", Ui.Px(15), GraphicsUnit.Pixel);
    readonly Timer anim = new Timer();
    readonly Stopwatch clock = new Stopwatch();
    Point start;
    bool dragging;
    int hover = -1;
    public Rectangle Sel;
    public float Anim; // drawer slide, 0 closed .. 1 open

    public static void Open()
    {
        if (Current != null) return;
        Toast.CloseNow();
        Rectangle vs = SystemInformation.VirtualScreen;
        Bitmap shot = new Bitmap(vs.Width, vs.Height, PixelFormat.Format32bppPArgb);
        using (Graphics g = Graphics.FromImage(shot)) g.CopyFromScreen(vs.Location, Point.Empty, vs.Size);
        Rectangle p = Screen.PrimaryScreen.Bounds, w = Screen.PrimaryScreen.WorkingArea;
        p.Offset(-vs.X, -vs.Y);
        w.Offset(-vs.X, -vs.Y);
        Current = new Overlay(shot, vs, p, w);
        Current.Show();
        Current.Activate();
    }

    public Overlay(Bitmap shot, Rectangle bounds, Rectangle primary, Rectangle work)
    {
        this.shot = shot;
        this.primary = primary;
        this.work = work;
        anim.Interval = 15;
        anim.Tick += delegate
        {
            Anim = Math.Min(1f, (float)clock.Elapsed.TotalMilliseconds / 200f);
            Invalidate(PanelArea());
            if (Anim >= 1) anim.Stop();
        };
        Rectangle all = new Rectangle(0, 0, shot.Width, shot.Height);
        dim = new Bitmap(shot.Width, shot.Height, PixelFormat.Format32bppPArgb);
        using (Graphics g = Graphics.FromImage(dim))
        using (SolidBrush b = new SolidBrush(Color.FromArgb(150, 0, 0, 0)))
        {
            g.DrawImage(shot, all, all, GraphicsUnit.Pixel);
            g.FillRectangle(b, all);
        }
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = bounds;
        TopMost = true;
        ShowInTaskbar = false;
        KeyPreview = true;
        Cursor = Cursors.Cross;
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint, true);
    }

    protected override void OnPaintBackground(PaintEventArgs e) { }
    protected override void OnPaint(PaintEventArgs e) { Draw(e.Graphics, e.ClipRectangle); }

    public void Draw(Graphics g, Rectangle clip)
    {
        g.CompositingMode = CompositingMode.SourceCopy;
        g.InterpolationMode = InterpolationMode.NearestNeighbor;
        g.DrawImage(dim, clip, clip, GraphicsUnit.Pixel);
        bool has = Sel.Width > 2 && Sel.Height > 2;
        if (has)
        {
            Rectangle r = Rectangle.Intersect(Sel, clip);
            if (r.Width > 0 && r.Height > 0) g.DrawImage(shot, r, r, GraphicsUnit.Pixel);
        }
        g.CompositingMode = CompositingMode.SourceOver;
        if (!dragging && Anim > 0) DrawPanel(g);
        if (has) DrawSelection(g);
        else if (!dragging) DrawHint(g);
    }

    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        clock.Start();
        anim.Start();
    }

    // ---- clipboard drawer, above the tray clock ----

    int RowH { get { return Ui.Px(62); } }
    int Head { get { return Ui.Px(46); } }
    static readonly Color PanelBg = Color.FromArgb(30, 31, 36), PanelLine = Color.FromArgb(44, 46, 54),
        PanelEdge = Color.FromArgb(66, 69, 80), PanelSub = Color.FromArgb(176, 179, 190), PanelHover = Color.FromArgb(46, 48, 57);

    int Rows()
    {
        int fit = (work.Height - Ui.Px(24) - Head - Ui.Px(8)) / RowH;
        return Math.Max(1, Math.Min(Math.Max(1, History.Items.Count), Math.Min(History.Max, fit)));
    }

    int ItemCount { get { return Math.Min(History.Items.Count, Rows()); } }

    Rectangle PanelRect()
    {
        int w = Ui.Px(400), h = Head + Rows() * RowH + Ui.Px(8);
        Rectangle r = new Rectangle(work.Right - w - Ui.Px(12), work.Bottom - h - Ui.Px(12), w, h);
        float e = 1 - (float)Math.Pow(1 - Anim, 3);
        r.Offset(0, (int)((1 - e) * (h + Ui.Px(12))));
        return r;
    }

    Rectangle PanelArea()
    {
        Rectangle r = PanelRect();
        int h = Head + Rows() * RowH + Ui.Px(8);
        return Rectangle.FromLTRB(r.Left - Ui.Px(12), work.Bottom - h - Ui.Px(24), r.Right + Ui.Px(12), work.Bottom);
    }

    public Rectangle ItemRect(int i)
    {
        Rectangle p = PanelRect();
        return new Rectangle(p.X + Ui.Px(6), p.Y + Head + i * RowH, p.Width - Ui.Px(12), RowH - Ui.Px(2));
    }

    int HitItem(Point pt)
    {
        if (dragging || Anim <= 0) return -1;
        for (int i = 0; i < ItemCount; i++) if (ItemRect(i).Contains(pt)) return i;
        return -1;
    }

    void DrawPanel(Graphics g)
    {
        GraphicsState state = g.Save();
        g.SetClip(Rectangle.FromLTRB(0, 0, Width, work.Bottom), CombineMode.Intersect);
        Ui.Smooth(g);
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit; // the overlay is opaque, so ClearType is safe
        Rectangle p = PanelRect();
        for (int s = 3; s >= 1; s--) // soft shadow so the panel lifts off the dimmed screen
            Ui.FillRound(g, Rectangle.Inflate(p, Ui.Px(s * 3), Ui.Px(s * 3)), Ui.Px(14 + s * 3), Color.FromArgb(28, 0, 0, 0));
        Ui.FillRound(g, p, Ui.Px(14), PanelBg);
        using (GraphicsPath path = Ui.Round(p, Ui.Px(14)))
        using (Pen e = new Pen(PanelEdge)) g.DrawPath(e, path);
        using (SolidBrush sub = new SolidBrush(PanelSub))
        using (SolidBrush text = new SolidBrush(Ui.Text))
        using (SolidBrush key = new SolidBrush(PanelLine))
        using (Pen line = new Pen(PanelLine))
        using (StringFormat one = new StringFormat(Ui.Typo))
        using (StringFormat mid = new StringFormat(Ui.Typo))
        {
            one.FormatFlags |= StringFormatFlags.NoWrap;
            one.Trimming = StringTrimming.EllipsisCharacter;
            mid.Alignment = mid.LineAlignment = StringAlignment.Center;
            g.DrawString(Ui.T("Clipboard", "Pano"), headFont, text, p.X + Ui.Px(16), p.Y + Ui.Px(15), Ui.Typo);
            string hint = Ui.T("click or press 1-0", "tıkla ya da 1-0");
            g.DrawString(hint, subFont, sub, p.Right - Ui.Px(16) - Ui.Measure(hint, subFont).Width, p.Y + Ui.Px(17), Ui.Typo);
            if (History.Items.Count == 0)
                g.DrawString(Ui.T("Things you copy show up here", "Kopyaladıkların burada görünür"),
                    rowFont, sub, p.X + Ui.Px(16), p.Y + Head + Ui.Px(18), Ui.Typo);
            for (int i = 0; i < ItemCount; i++)
            {
                Clip c = History.Items[i];
                Rectangle r = ItemRect(i);
                if (i == hover) Ui.FillRound(g, r, Ui.Px(10), PanelHover);
                else if (i > 0 && i - 1 != hover) g.DrawLine(line, r.X + Ui.Px(10), r.Y - 1, r.Right - Ui.Px(10), r.Y - 1);
                Rectangle tb = new Rectangle(r.X + Ui.Px(10), r.Y + (r.Height - Ui.Px(40)) / 2, Ui.Px(56), Ui.Px(40));
                string title, info;
                if (c.Thumb != null)
                {
                    g.DrawImage(c.Thumb, tb.X + (tb.Width - c.Thumb.Width) / 2, tb.Y + (tb.Height - c.Thumb.Height) / 2, c.Thumb.Width, c.Thumb.Height);
                    title = Ui.T("Image", "Görsel");
                    info = c.Image.Width + " × " + c.Image.Height;
                }
                else
                {
                    Ui.FillRound(g, tb, Ui.Px(8), PanelLine);
                    g.DrawString("Aa", rowFont, sub, tb, mid);
                    title = Ui.OneLine(c.Text, 120);
                    info = c.Text.Length + Ui.T(" chars", " karakter");
                }
                Rectangle kc = new Rectangle(r.Right - Ui.Px(34), r.Y + (r.Height - Ui.Px(24)) / 2, Ui.Px(24), Ui.Px(24));
                Ui.FillRound(g, kc, Ui.Px(6), i == hover ? PanelEdge : PanelLine);
                g.DrawString(((i + 1) % 10).ToString(), subFont, text, kc, mid);
                float tx = tb.Right + Ui.Px(12), tw = kc.Left - Ui.Px(10) - tx;
                float ty = r.Y + (r.Height - Ui.Px(42)) / 2f;
                g.DrawString(title, rowFont, text, new RectangleF(tx, ty, tw, Ui.Px(23)), one);
                g.DrawString(info + "  ·  " + History.Ago(c.At), subFont, sub, new RectangleF(tx, ty + Ui.Px(24), tw, Ui.Px(19)), one);
            }
        }
        g.Restore(state);
    }

    public void Pick(int i)
    {
        if (i < 0 || i >= ItemCount) return;
        Clip c = History.Items[i];
        Close();
        History.Use(c);
        Toast.Show(c.Image, c.Image != null ? c.Image.Width + " × " + c.Image.Height : Ui.OneLine(c.Text, 40), c.Image != null);
    }

    void DrawSelection(Graphics g)
    {
        Rectangle s = Sel;
        using (Pen p = new Pen(Color.FromArgb(220, Ui.Text))) g.DrawRectangle(p, s.X, s.Y, s.Width - 1, s.Height - 1);
        Ui.Smooth(g);
        int k = Math.Min(Ui.Px(16), Math.Min(s.Width / 2, s.Height / 2));
        int l = s.Left, t = s.Top, r = s.Right - 1, b = s.Bottom - 1;
        using (Pen p = new Pen(Ui.Accent, Ui.Px(3)))
        {
            p.StartCap = p.EndCap = LineCap.Round;
            p.LineJoin = LineJoin.Round;
            g.DrawLines(p, new[] { new Point(l, t + k), new Point(l, t), new Point(l + k, t) });
            g.DrawLines(p, new[] { new Point(r - k, t), new Point(r, t), new Point(r, t + k) });
            g.DrawLines(p, new[] { new Point(l, b - k), new Point(l, b), new Point(l + k, b) });
            g.DrawLines(p, new[] { new Point(r - k, b), new Point(r, b), new Point(r, b - k) });
        }
        string txt;
        RectangleF br = BadgeRect(s, out txt);
        Ui.FillRound(g, br, Ui.Px(8), Ui.Pill);
        using (SolidBrush tb = new SolidBrush(Ui.Text))
        using (StringFormat f = new StringFormat(Ui.Typo))
        {
            f.Alignment = f.LineAlignment = StringAlignment.Center;
            g.DrawString(txt, badgeFont, tb, br, f);
        }
    }

    public RectangleF BadgeRect(Rectangle s, out string txt)
    {
        txt = s.Width + " × " + s.Height;
        SizeF m = Ui.Measure(txt, badgeFont);
        float w = m.Width + Ui.Px(18), h = m.Height + Ui.Px(10);
        float y = s.Bottom + Ui.Px(10);
        if (y + h > shot.Height) y = s.Top - Ui.Px(10) - h;
        if (y < 0) y = s.Bottom - Ui.Px(10) - h;
        float x = Math.Min(Math.Max(s.Left, 0), shot.Width - w);
        return new RectangleF(x, y, w, h);
    }

    RectangleF HintLayout(out string a, out string b, out SizeF ma)
    {
        a = Ui.T("Drag to select", "Seçmek için sürükle");
        b = Ui.T("Esc to cancel", "Esc iptal");
        ma = Ui.Measure(a, hintFont);
        SizeF mb = Ui.Measure(b, hintFont);
        float gap = Ui.Px(14), padx = Ui.Px(18), pady = Ui.Px(10);
        float tw = ma.Width + gap + mb.Width, th = Math.Max(ma.Height, mb.Height);
        float cx = primary.X + primary.Width / 2f;
        return new RectangleF(cx - tw / 2 - padx, primary.Y + Ui.Px(28), tw + padx * 2, th + pady * 2);
    }

    void DrawHint(Graphics g)
    {
        Ui.Smooth(g);
        string a, b;
        SizeF ma;
        RectangleF pill = HintLayout(out a, out b, out ma);
        Ui.FillRound(g, pill, pill.Height / 2, Ui.Pill);
        float x = pill.X + Ui.Px(18), y = pill.Y + Ui.Px(10);
        using (SolidBrush t = new SolidBrush(Ui.Text)) g.DrawString(a, hintFont, t, x, y, Ui.Typo);
        using (SolidBrush m = new SolidBrush(Ui.Muted)) g.DrawString(b, hintFont, m, x + ma.Width + Ui.Px(14), y, Ui.Typo);
    }

    Rectangle Damage(Rectangle s)
    {
        if (s.Width <= 2 || s.Height <= 2) return Rectangle.Empty;
        string t;
        Rectangle badge = Rectangle.Inflate(Rectangle.Ceiling(BadgeRect(s, out t)), 2, 2);
        return Rectangle.Union(Rectangle.Inflate(s, Ui.Px(4), Ui.Px(4)), badge);
    }

    static Rectangle Union(Rectangle a, Rectangle b)
    {
        if (a.IsEmpty) return b;
        if (b.IsEmpty) return a;
        return Rectangle.Union(a, b);
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (e.Button == MouseButtons.Right) Close();
        else if (e.Button == MouseButtons.Left) Down(e.Location);
    }
    protected override void OnMouseMove(MouseEventArgs e)
    {
        if (dragging) { Drag(e.Location); return; }
        int h = HitItem(e.Location);
        if (h == hover) return;
        if (hover >= 0) Invalidate(Rectangle.Inflate(ItemRect(hover), 2, 2));
        if (h >= 0) Invalidate(Rectangle.Inflate(ItemRect(h), 2, 2));
        hover = h;
        Cursor = h >= 0 ? Cursors.Hand : Cursors.Cross;
    }
    protected override void OnMouseUp(MouseEventArgs e) { if (e.Button == MouseButtons.Left) Up(e.Location); }
    protected override void OnKeyDown(KeyEventArgs e)
    {
        if (e.KeyCode == Keys.Escape) Close();
        else if (e.KeyCode >= Keys.D0 && e.KeyCode <= Keys.D9) Pick((e.KeyCode - Keys.D0 + 9) % 10);
        else if (e.KeyCode >= Keys.NumPad0 && e.KeyCode <= Keys.NumPad9) Pick((e.KeyCode - Keys.NumPad0 + 9) % 10);
    }

    public void Down(Point p)
    {
        string a, b;
        SizeF ma;
        if (Anim > 0 && PanelRect().Contains(p)) { Pick(HitItem(p)); return; }
        Invalidate(PanelArea());
        dragging = true;
        start = p;
        Sel = Rectangle.Empty;
        Invalidate(Rectangle.Inflate(Rectangle.Ceiling(HintLayout(out a, out b, out ma)), 2, 2));
    }

    public void Drag(Point p)
    {
        Rectangle old = Damage(Sel);
        Sel = Rectangle.Intersect(new Rectangle(0, 0, shot.Width, shot.Height), Rectangle.FromLTRB(
            Math.Min(start.X, p.X), Math.Min(start.Y, p.Y), Math.Max(start.X, p.X), Math.Max(start.Y, p.Y)));
        Rectangle d = Union(old, Damage(Sel));
        if (!d.IsEmpty) Invalidate(d);
    }

    public void Up(Point p)
    {
        if (!dragging) return;
        Drag(p);
        dragging = false;
        Bitmap result = null;
        if (Sel.Width > 2 && Sel.Height > 2)
            using (Bitmap c = shot.Clone(Sel, PixelFormat.Format32bppArgb)) result = new Bitmap(c);
        Close();
        if (result == null) return;
        Ui.Copy(result);
        Toast.Show(result, result.Width + " × " + result.Height, true);
    }

    protected override void OnFormClosed(FormClosedEventArgs e)
    {
        if (Current == this) Current = null;
        anim.Dispose();
        rowFont.Dispose();
        subFont.Dispose();
        headFont.Dispose();
        shot.Dispose();
        dim.Dispose();
        hintFont.Dispose();
        badgeFont.Dispose();
        base.OnFormClosed(e);
    }
}

class Toast : Form
{
    static Toast current;
    public static bool Silent;
    public static Toast Current { get { return current; } }
    readonly Bitmap frame, source;
    readonly bool editable; // an image snip: clicking the toast opens the markup window
    readonly Timer timer = new Timer();
    readonly Stopwatch clock = new Stopwatch();
    IntPtr dc, hbmp, old;
    double t, last;

    public static void Show(Bitmap img, string sub, bool editable)
    {
        CloseNow();
        current = new Toast(img, sub, editable);
        current.Show();
    }

    public static void CloseNow() { if (current != null) current.Close(); }

    Toast(Bitmap img, string sub, bool editable)
    {
        this.editable = editable && img != null;
        source = img;
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        if (this.editable) Cursor = Cursors.Hand;
        frame = Render(img, sub, this.editable ? Ui.T("Click to mark up", "Tıkla, işaretle") : null);
        Rectangle a = Screen.PrimaryScreen.WorkingArea;
        Bounds = new Rectangle(a.X + (a.Width - frame.Width) / 2, a.Bottom - frame.Height - Ui.Px(48), frame.Width, frame.Height);
        timer.Interval = 15;
        timer.Tick += delegate { Tick(); };
    }

    // layered + tool window + topmost + no activate; click-through unless it can be clicked to edit
    protected override CreateParams CreateParams
    {
        get { CreateParams cp = base.CreateParams; cp.ExStyle |= 0x80000 | 0x80 | 0x8 | 0x8000000 | (editable ? 0 : 0x20); return cp; }
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        base.OnMouseUp(e);
        if (!editable || e.Button != MouseButtons.Left) return;
        Bitmap img = source;
        Close();
        Editor.Open(img);
    }
    protected override bool ShowWithoutActivation { get { return true; } }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        IntPtr screen = N.GetDC(IntPtr.Zero);
        dc = N.CreateCompatibleDC(screen);
        N.ReleaseDC(IntPtr.Zero, screen);
        hbmp = frame.GetHbitmap(Color.FromArgb(0));
        old = N.SelectObject(dc, hbmp);
        Push(0);
        clock.Start();
        timer.Start();
    }

    void Push(int alpha)
    {
        if (Silent) alpha = 0;
        N.PT pos = new N.PT(Left, Top), size = new N.PT(frame.Width, frame.Height), src = new N.PT(0, 0);
        N.BLEND b = new N.BLEND { Alpha = (byte)alpha, Format = 1 };
        N.UpdateLayeredWindow(Handle, IntPtr.Zero, ref pos, ref size, dc, ref src, 0, ref b, 2);
    }

    void Tick()
    {
        double now = clock.Elapsed.TotalMilliseconds;
        t += now - last;
        last = now;
        if (editable && t > 120 && Bounds.Contains(Cursor.Position)) t = 120; // stay while hovered
        double hold = editable ? 3500 : 1500;
        if (t < 120) Push((int)(250 * t / 120));
        else if (t < hold) Push(250);
        else if (t < hold + 250) Push((int)(250 * (hold + 250 - t) / 250));
        else Close();
    }

    // img may be null (text item): then there is no thumbnail column. hint (accent) follows the sub line.
    public static Bitmap Render(Bitmap img, string b, string hint)
    {
        string sep = hint == null ? "" : "  ·  ";
        int pad = Ui.Px(12), th = Ui.Px(44), maxw = Ui.Px(72);
        int tw = 0, tht = 0, col = -pad;
        if (img != null)
        {
            float k = Math.Min(1f, Math.Min((float)maxw / img.Width, (float)th / img.Height));
            tw = Math.Max(1, (int)(img.Width * k));
            tht = Math.Max(1, (int)(img.Height * k));
            col = Math.Max(tw, Ui.Px(32));
        }
        string a = Ui.T("Copied to clipboard", "Panoya kopyalandı");
        using (Font f1 = Ui.Font(15))
        using (Font f2 = Ui.Font(12))
        {
            SizeF ma = Ui.Measure(a, f1), mb = Ui.Measure(b + sep + hint, f2);
            int W = pad * 3 + col + (int)Math.Ceiling(Math.Max(ma.Width, mb.Width)) + Ui.Px(6);
            int H = pad * 2 + th;
            Bitmap bmp = new Bitmap(W, H, PixelFormat.Format32bppArgb);
            using (Graphics g = Graphics.FromImage(bmp))
            {
                Ui.Smooth(g);
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                RectangleF box = new RectangleF(0.5f, 0.5f, W - 1, H - 1);
                Ui.FillRound(g, box, Ui.Px(14), Ui.Pill);
                using (GraphicsPath p = Ui.Round(box, Ui.Px(14)))
                using (Pen e = new Pen(Ui.Edge)) g.DrawPath(e, p);
                if (img != null) g.DrawImage(img, new Rectangle(pad + (col - tw) / 2, (H - tht) / 2, tw, tht));
                float tx = pad * 2 + col, gap = Ui.Px(2), ty = (H - (ma.Height + gap + mb.Height)) / 2f;
                using (SolidBrush t1 = new SolidBrush(Ui.Text)) g.DrawString(a, f1, t1, tx, ty, Ui.Typo);
                using (SolidBrush t2 = new SolidBrush(Ui.Muted)) g.DrawString(b + sep, f2, t2, tx, ty + ma.Height + gap, Ui.Typo);
                if (hint != null)
                    using (SolidBrush t3 = new SolidBrush(Ui.Accent))
                        g.DrawString(hint, f2, t3, tx + Ui.Measure(b + sep, f2).Width, ty + ma.Height + gap, Ui.Typo);
            }
            return bmp;
        }
    }

    protected override void OnFormClosed(FormClosedEventArgs e)
    {
        timer.Dispose();
        N.SelectObject(dc, old);
        N.DeleteObject(hbmp);
        N.DeleteDC(dc);
        frame.Dispose();
        if (current == this) current = null;
        base.OnFormClosed(e);
    }
}

// Mark up a snip in red: box, arrow or freehand pen. Enter or Ctrl+C copies the marked image.
class Editor : Form
{
    public enum Tool { Box, Arrow, Pen }
    class Mark { public Tool Kind; public List<PointF> Pts = new List<PointF>(); }
    public static Editor Current;
    public static bool Silent;
    static readonly Color Red = Color.FromArgb(235, 59, 59);
    static readonly Color Bg = Color.FromArgb(30, 31, 36), Btn = Color.FromArgb(44, 46, 54), BtnHot = Color.FromArgb(60, 63, 74);
    readonly Bitmap img;
    readonly List<Mark> marks = new List<Mark>();
    readonly Font font = Ui.Font(14), small = Ui.Font(12);
    readonly float k; // screen px per image px
    public readonly Rectangle View;
    public readonly Rectangle[] Buttons = new Rectangle[6]; // box, arrow, pen, undo, copy, close
    Mark live;
    Tool tool = Tool.Box;
    int hot = -1;

    public static void Open(Bitmap img)
    {
        if (Current != null) Current.Close();
        Current = new Editor(img);
        Current.Show();
        Current.Activate();
    }

    static string Label(int i)
    {
        switch (i)
        {
            case 0: return Ui.T("Box", "Kutu");
            case 1: return Ui.T("Arrow", "Ok");
            case 2: return Ui.T("Pen", "Kalem");
            case 3: return Ui.T("Undo", "Geri al");
            case 4: return Ui.T("Copy", "Kopyala");
            default: return "×";
        }
    }

    public Editor(Bitmap source)
    {
        img = new Bitmap(source);
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        TopMost = true;
        KeyPreview = true;
        Text = "Snip";
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.UserPaint, true);
        if (Silent) { Opacity = 0; ShowInTaskbar = false; }

        int pad = Ui.Px(12), bar = Ui.Px(56), h = Ui.Px(34), y = (bar - h) / 2 + Ui.Px(2), x = pad;
        for (int i = 0; i < 4; i++)
        {
            int w = (int)Ui.Measure(Label(i), font).Width + Ui.Px(i < 3 ? 44 : 26);
            Buttons[i] = new Rectangle(x, y, w, h);
            x += w + Ui.Px(i == 2 ? 14 : 6);
        }
        int cw = (int)(Ui.Measure(Label(4), font).Width + Ui.Measure("Enter", small).Width) + Ui.Px(36);
        int minW = x + Ui.Px(16) + cw + Ui.Px(6) + h + pad;
        Rectangle wa = Screen.FromPoint(Cursor.Position).WorkingArea;
        k = Math.Min(1f, Math.Min((wa.Width * 0.85f - pad * 2) / img.Width, (wa.Height * 0.85f - bar - pad) / img.Height));
        int vw = Math.Max(1, (int)(img.Width * k)), vh = Math.Max(1, (int)(img.Height * k));
        int W = Math.Max(vw + pad * 2, minW), H = bar + vh + pad;
        View = new Rectangle((W - vw) / 2, bar, vw, vh);
        Buttons[5] = new Rectangle(W - pad - h, y, h, h);
        Buttons[4] = new Rectangle(Buttons[5].X - Ui.Px(6) - cw, y, cw, h);
        Bounds = new Rectangle(wa.X + (wa.Width - W) / 2, wa.Y + (wa.Height - H) / 2, W, H);
    }

    float Stroke { get { return Math.Max(2f, Ui.Px(4) / k); } } // ~4 px on screen, in image pixels

    public void Add(Tool kind, params PointF[] pts)
    {
        Mark m = new Mark { Kind = kind };
        m.Pts.AddRange(pts);
        marks.Add(m);
    }

    protected override void OnPaintBackground(PaintEventArgs e) { }
    protected override void OnPaint(PaintEventArgs e) { Draw(e.Graphics); }

    public void Draw(Graphics g)
    {
        g.Clear(Bg);
        Ui.Smooth(g);
        g.TextRenderingHint = TextRenderingHint.ClearTypeGridFit;
        for (int i = 0; i < Buttons.Length; i++) DrawButton(g, i);
        g.InterpolationMode = k < 1 ? InterpolationMode.HighQualityBicubic : InterpolationMode.NearestNeighbor;
        g.DrawImage(img, View, new Rectangle(0, 0, img.Width, img.Height), GraphicsUnit.Pixel);
        g.SmoothingMode = SmoothingMode.None;
        using (Pen edge = new Pen(Ui.Edge))
        {
            g.DrawRectangle(edge, View.X - 1, View.Y - 1, View.Width + 1, View.Height + 1);
            g.DrawRectangle(edge, 0, 0, Width - 1, Height - 1);
        }
        GraphicsState s = g.Save();
        g.SetClip(View);
        g.TranslateTransform(View.X, View.Y);
        g.ScaleTransform(k, k);
        Ui.Smooth(g);
        foreach (Mark m in marks) DrawMark(g, m, Stroke);
        if (live != null) DrawMark(g, live, Stroke);
        g.Restore(s);
    }

    void DrawButton(Graphics g, int i)
    {
        Rectangle r = Buttons[i];
        bool sel = i < 3 && (int)tool == i, primary = i == 4;
        Color fill = primary ? (hot == i ? Color.FromArgb(150, 163, 255) : Ui.Accent) : (sel || hot == i) ? BtnHot : i == 5 ? Bg : Btn;
        Ui.FillRound(g, r, Ui.Px(8), fill);
        Color fg = primary ? Color.FromArgb(18, 20, 28) : Ui.Text;
        string label = Label(i);
        SizeF m = Ui.Measure(label, font);
        float tx = r.X + Ui.Px(13), ty = r.Y + (r.Height - m.Height) / 2f;
        if (i < 3)
        {
            DrawIcon(g, i, new RectangleF(r.X + Ui.Px(12), r.Y + (r.Height - Ui.Px(14)) / 2f, Ui.Px(14), Ui.Px(14)), sel ? Red : Ui.Muted);
            tx = r.X + Ui.Px(34);
        }
        if (i == 5) tx = r.X + (r.Width - m.Width) / 2f;
        using (SolidBrush b = new SolidBrush(fg)) g.DrawString(label, font, b, tx, ty, Ui.Typo);
        if (primary)
            using (SolidBrush b = new SolidBrush(Color.FromArgb(150, 18, 20, 28)))
                g.DrawString("Enter", small, b, r.Right - Ui.Px(12) - Ui.Measure("Enter", small).Width,
                    r.Y + (r.Height - Ui.Measure("Enter", small).Height) / 2f, Ui.Typo);
    }

    static void DrawIcon(Graphics g, int i, RectangleF r, Color c)
    {
        using (Pen p = new Pen(c, Ui.Px(2)))
        {
            p.StartCap = p.EndCap = LineCap.Round;
            p.LineJoin = LineJoin.Round;
            if (i == 0) using (GraphicsPath path = Ui.Round(r, Ui.Px(3))) g.DrawPath(p, path);
            else if (i == 1)
                using (AdjustableArrowCap cap = new AdjustableArrowCap(2.4f, 2.4f, true))
                {
                    p.CustomEndCap = cap;
                    g.DrawLine(p, r.Left + 1, r.Bottom - 1, r.Right - 2, r.Top + 2);
                }
            else g.DrawBezier(p, r.Left, r.Bottom - 2, r.Left + r.Width * 0.35f, r.Top - 3, r.Left + r.Width * 0.6f, r.Bottom + 3, r.Right, r.Top + 2);
        }
    }

    static void DrawMark(Graphics g, Mark m, float w)
    {
        if (m.Pts.Count < 2) return;
        PointF a = m.Pts[0], b = m.Pts[m.Pts.Count - 1];
        using (Pen p = new Pen(Red, w))
        {
            p.StartCap = p.EndCap = LineCap.Round;
            p.LineJoin = LineJoin.Round;
            if (m.Kind == Tool.Box)
            {
                RectangleF r = RectangleF.FromLTRB(Math.Min(a.X, b.X), Math.Min(a.Y, b.Y), Math.Max(a.X, b.X), Math.Max(a.Y, b.Y));
                if (r.Width < 1 || r.Height < 1) return;
                using (GraphicsPath path = Ui.Round(r, Math.Max(0.5f, Math.Min(w * 1.5f, Math.Min(r.Width, r.Height) / 2))))
                    g.DrawPath(p, path);
            }
            else if (m.Kind == Tool.Arrow)
                using (AdjustableArrowCap cap = new AdjustableArrowCap(3.2f, 3.6f, true))
                {
                    p.CustomEndCap = cap;
                    g.DrawLine(p, a, b);
                }
            else g.DrawLines(p, m.Pts.ToArray());
        }
    }

    PointF ToImg(Point p)
    {
        return new PointF(Math.Max(0, Math.Min(img.Width, (p.X - View.X) / k)), Math.Max(0, Math.Min(img.Height, (p.Y - View.Y) / k)));
    }

    int HitButton(Point p)
    {
        for (int i = 0; i < Buttons.Length; i++) if (Buttons[i].Contains(p)) return i;
        return -1;
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left) return;
        int b = HitButton(e.Location);
        if (b >= 0) { Press(b); return; }
        if (e.Y < View.Y - Ui.Px(4)) // empty toolbar area moves the window
        {
            N.ReleaseCapture();
            N.SendMessage(Handle, 0xA1, (IntPtr)2, IntPtr.Zero); // WM_NCLBUTTONDOWN, HTCAPTION
            return;
        }
        live = new Mark { Kind = tool };
        live.Pts.Add(ToImg(e.Location));
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        if (live != null)
        {
            PointF q = ToImg(e.Location), lastPt = live.Pts[live.Pts.Count - 1];
            if (live.Kind == Tool.Pen)
            {
                if (Math.Abs(q.X - lastPt.X) + Math.Abs(q.Y - lastPt.Y) >= 1.5f / k) live.Pts.Add(q);
            }
            else if (live.Pts.Count == 1) live.Pts.Add(q);
            else live.Pts[1] = q;
            Invalidate(View);
            return;
        }
        int h = HitButton(e.Location);
        Cursor = h >= 0 ? Cursors.Hand : View.Contains(e.Location) ? Cursors.Cross : Cursors.Default;
        if (h != hot) { hot = h; Invalidate(); }
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        if (live == null) return;
        PointF a = live.Pts[0], b = live.Pts[live.Pts.Count - 1];
        if (live.Pts.Count >= 2 && Math.Abs(a.X - b.X) + Math.Abs(a.Y - b.Y) > 3 / k) marks.Add(live);
        live = null;
        Invalidate();
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        base.OnMouseLeave(e);
        if (hot != -1) { hot = -1; Invalidate(); }
    }

    void Press(int b)
    {
        if (b < 3) tool = (Tool)b;
        else if (b == 3) { if (marks.Count > 0) marks.RemoveAt(marks.Count - 1); }
        else if (b == 4) { Finish(); return; }
        else { Close(); return; }
        Invalidate();
    }

    protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
    {
        switch (keyData)
        {
            case Keys.Enter: case Keys.Control | Keys.C: Finish(); return true;
            case Keys.Escape: Close(); return true;
            case Keys.Control | Keys.Z: Press(3); return true;
            case Keys.D1: case Keys.NumPad1: Press(0); return true;
            case Keys.D2: case Keys.NumPad2: Press(1); return true;
            case Keys.D3: case Keys.NumPad3: Press(2); return true;
        }
        return base.ProcessCmdKey(ref msg, keyData);
    }

    public Bitmap RenderMarked()
    {
        Bitmap b = new Bitmap(img.Width, img.Height, PixelFormat.Format32bppArgb);
        using (Graphics g = Graphics.FromImage(b))
        {
            g.DrawImage(img, new Rectangle(0, 0, img.Width, img.Height));
            Ui.Smooth(g);
            foreach (Mark m in marks) DrawMark(g, m, Stroke);
        }
        return b;
    }

    // With no marks the plain snip is already on the clipboard, so just close.
    public void Finish()
    {
        if (marks.Count == 0) { Close(); return; }
        Bitmap result = RenderMarked();
        Close();
        Ui.Copy(result);
        Toast.Show(result, result.Width + " × " + result.Height, false);
    }

    protected override void OnFormClosed(FormClosedEventArgs e)
    {
        if (Current == this) Current = null;
        img.Dispose();
        font.Dispose();
        small.Dispose();
        base.OnFormClosed(e);
    }
}

class Listener : NativeWindow
{
    public Listener()
    {
        CreateHandle(new CreateParams());
        N.AddClipboardFormatListener(Handle);
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x31D) History.Changed(); // WM_CLIPBOARDUPDATE
        base.WndProc(ref m);
    }
}

class Host : NativeWindow
{
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    NotifyIcon tray;

    public bool Start()
    {
        CreateHandle(new CreateParams());
        if (!N.RegisterHotKey(Handle, 1, 0x2 | 0x4000, (uint)Keys.Q)) return false; // Ctrl, no repeat
        N.AddClipboardFormatListener(Handle);
        History.Capture();

        IntPtr[] large = new IntPtr[1], small = new IntPtr[1];
        N.ExtractIconEx(Application.ExecutablePath, 0, large, small, 1);
        tray = new NotifyIcon();
        tray.Icon = small[0] != IntPtr.Zero ? Icon.FromHandle(small[0]) : SystemIcons.Application;
        tray.Text = "Snip (Ctrl+Q)";
        tray.ContextMenuStrip = BuildMenu();
        tray.MouseClick += delegate(object s, MouseEventArgs e) { if (e.Button == MouseButtons.Left) Later(Overlay.Open); };
        tray.Visible = true;
        return true;
    }

    ContextMenuStrip BuildMenu()
    {
        ContextMenuStrip menu = new ContextMenuStrip();
        menu.Items.Add(Ui.T("Snip", "Kes") + "\tCtrl+Q", null, delegate { Later(Overlay.Open); });
        ToolStripMenuItem auto = new ToolStripMenuItem(Ui.T("Start with Windows", "Windows ile başlat"));
        auto.Checked = AutoStart;
        auto.Click += delegate { AutoStart = !AutoStart; auto.Checked = AutoStart; };
        menu.Items.Add(auto);
        ToolStripMenuItem language = new ToolStripMenuItem(Ui.T("Language", "Dil"));
        foreach (string[] l in new[] { new[] { "en", "English" }, new[] { "tr", "Türkçe" } })
        {
            string code = l[0];
            ToolStripMenuItem item = new ToolStripMenuItem(l[1]);
            item.Checked = Ui.Lang == code;
            item.Click += delegate
            {
                Ui.Lang = code;
                tray.ContextMenuStrip = BuildMenu();
            };
            language.DropDownItems.Add(item);
        }
        menu.Items.Add(language);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add(Ui.T("Quit", "Çık"), null, delegate { tray.Visible = false; Application.Exit(); });
        return menu;
    }

    // let the menu fade out before the screen is captured
    static void Later(Action a)
    {
        Timer t = new Timer();
        t.Interval = 200;
        t.Tick += delegate { t.Dispose(); a(); };
        t.Start();
    }

    static bool AutoStart
    {
        get { using (RegistryKey k = Registry.CurrentUser.OpenSubKey(RunKey)) return k != null && k.GetValue("Snip") != null; }
        set
        {
            using (RegistryKey k = Registry.CurrentUser.CreateSubKey(RunKey))
            {
                if (value) k.SetValue("Snip", "\"" + Application.ExecutablePath + "\"");
                else k.DeleteValue("Snip", false);
            }
        }
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x312) Overlay.Open(); // WM_HOTKEY
        else if (m.Msg == 0x31D) History.Changed(); // WM_CLIPBOARDUPDATE
        base.WndProc(ref m);
    }
}

static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        if (Array.IndexOf(args, "--en") >= 0) Ui.Forced = "en";
        int li = Array.IndexOf(args, "--lang");
        if (li >= 0 && li + 1 < args.Length) Ui.Lang = args[li + 1];
        try { N.SetProcessDpiAwareness(2); } catch { N.SetProcessDPIAware(); }
        using (Graphics g = Graphics.FromHwnd(IntPtr.Zero)) Ui.Scale = g.DpiX / 96f;
        Application.EnableVisualStyles();
        if (args.Length > 0 && args[0] == "--test") return SelfTest();
        if (args.Length > 1 && args[0] == "--shot")
        {
            Shot(args[1], args.Length > 2 && !args[2].StartsWith("--") ? args[2] : null, Array.IndexOf(args, "--drawer") >= 0, Array.IndexOf(args, "--markup") >= 0);
            return 0;
        }

        Host host = new Host();
        if (!host.Start())
        {
            MessageBox.Show(Ui.T("Ctrl+Q is already taken. Snip may already be running.",
                "Ctrl+Q zaten kullanımda. Snip zaten çalışıyor olabilir."), "Snip");
            return 1;
        }
        Application.Run();
        return 0;
    }

    static Bitmap Backdrop(int w, int h, string path)
    {
        Bitmap b = new Bitmap(w, h, PixelFormat.Format32bppPArgb);
        using (Graphics g = Graphics.FromImage(b))
        {
            if (path == null) g.Clear(Color.FromArgb(200, 205, 215));
            else using (Image src = Image.FromFile(path)) g.DrawImage(src, new Rectangle(0, 0, w, h));
        }
        return b;
    }

    static void Pump(int ms)
    {
        Stopwatch w = Stopwatch.StartNew();
        while (w.ElapsedMilliseconds < ms) { Application.DoEvents(); System.Threading.Thread.Sleep(5); }
    }

    // The real path: a clipboard listener window, copies made the way Snip and other apps make them.
    static bool ListenerTest()
    {
        History.Items.Clear();
        Listener l = new Listener();
        using (Bitmap b = new Bitmap(120, 80))
        {
            using (Graphics g = Graphics.FromImage(b)) g.Clear(Color.Teal);
            Ui.Copy(b);
        }
        Pump(400);
        int afterImage = History.Items.Count;
        Clipboard.SetText("listener text");
        Pump(400);
        int afterText = History.Items.Count;
        DataObject office = new DataObject(); // like Excel: text and a picture of it
        office.SetText("cell A1");
        using (Bitmap b = new Bitmap(60, 20)) { office.SetImage(b); Ui.Copy(office); }
        Pump(400);
        int afterOffice = History.Items.Count;
        bool ok = afterImage == 1 && afterText == 2 && afterOffice == 3 && History.Items[0].Text == "cell A1";
        History.Use(History.Items[1]); // re-copy from the drawer must not add a new item
        Pump(400);
        ok &= History.Items.Count == 3 && History.Items[0].Text == "listener text";
        ProcessStartInfo psi = new ProcessStartInfo("clip.exe") { UseShellExecute = false, RedirectStandardInput = true, CreateNoWindow = true };
        using (Process clip = Process.Start(psi)) { clip.StandardInput.Write("from another app"); clip.StandardInput.Close(); clip.WaitForExit(); }
        Pump(400);
        ok &= History.Items.Count == 4 && History.Items[0].Text == "from another app";
        Console.WriteLine("listener " + (ok ? "OK" : "FAIL") + " counts " + afterImage + "/" + afterText + "/" + afterOffice + "/" + History.Items.Count);
        l.DestroyHandle();
        History.Items.Clear();
        return ok;
    }

    // Drives the overlay and toast fully transparent, so nothing shows on screen.
    static int SelfTest()
    {
        Toast.Silent = true;
        bool okL = ListenerTest();
        using (Bitmap b = new Bitmap(200, 100))
        {
            using (Graphics g = Graphics.FromImage(b)) g.CopyFromScreen(0, 0, 0, 0, b.Size);
            Ui.Copy(b);
        }
        Image got = Clipboard.GetImage();
        bool ok1 = got != null && got.Size == new Size(200, 100);
        Console.WriteLine("clipboard " + (ok1 ? "OK" : "FAIL"));

        Overlay o = new Overlay(Backdrop(800, 600, null), new Rectangle(0, 0, 800, 600), new Rectangle(0, 0, 800, 600), new Rectangle(0, 0, 800, 600));
        o.Opacity = 0;
        o.Show();
        o.Down(new Point(100, 100));
        o.Drag(new Point(250, 200));
        string badge;
        o.BadgeRect(o.Sel, out badge);
        o.Up(new Point(400, 300));
        Application.DoEvents();
        got = Clipboard.GetImage();
        bool ok2 = got != null && got.Size == new Size(300, 200) && o.IsDisposed && badge == "150 × 100";
        Console.WriteLine("overlay " + (ok2 ? "OK" : "FAIL " + (got == null ? "no image" : got.Size.ToString()) + " " + badge));
        Toast.CloseNow();

        // drawer: the snip above is item 0 (added by hand, no listener here); pick text item 1 by click, then key 2
        History.Add(new Clip { Image = new Bitmap(got) });
        History.Add(new Clip { Text = "second" });
        History.Add(new Clip { Text = "hello snip" });
        History.Add(new Clip { Text = "second" }); // duplicate text moves to the top
        bool ok3 = History.Items.Count == 3 && History.Items[0].Text == "second";
        o = new Overlay(Backdrop(800, 600, null), new Rectangle(0, 0, 800, 600), new Rectangle(0, 0, 800, 600), new Rectangle(0, 0, 800, 560));
        o.Opacity = 0;
        o.Show();
        o.Anim = 1;
        Rectangle r = o.ItemRect(1);
        o.Down(new Point(r.X + r.Width / 2, r.Y + r.Height / 2));
        Application.DoEvents();
        ok3 &= Clipboard.GetText() == "hello snip" && o.IsDisposed && History.Items[0].Text == "hello snip";
        Console.WriteLine("drawer " + (ok3 ? "OK" : "FAIL " + Clipboard.GetText()));
        Toast.CloseNow();
        bool ok4 = MarkupTest();
        return okL && ok1 && ok2 && ok3 && ok4 ? 0 : 1;
    }

    static IntPtr XY(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }

    static void Click(IntPtr h, Point p)
    {
        N.PostMessage(h, 0x201, (IntPtr)1, XY(p.X, p.Y)); // WM_LBUTTONDOWN
        N.PostMessage(h, 0x202, IntPtr.Zero, XY(p.X, p.Y)); // WM_LBUTTONUP
        Pump(80);
    }

    static void DragOn(IntPtr h, Point a, Point b)
    {
        N.PostMessage(h, 0x201, (IntPtr)1, XY(a.X, a.Y));
        for (int i = 1; i <= 8; i++)
            N.PostMessage(h, 0x200, (IntPtr)1, XY(a.X + (b.X - a.X) * i / 8, a.Y + (b.Y - a.Y) * i / 8)); // WM_MOUSEMOVE
        N.PostMessage(h, 0x202, IntPtr.Zero, XY(b.X, b.Y));
        Pump(80);
    }

    static void Key(IntPtr h, Keys k)
    {
        N.PostMessage(h, 0x100, (IntPtr)(int)k, IntPtr.Zero); // WM_KEYDOWN
        N.PostMessage(h, 0x101, (IntPtr)(int)k, IntPtr.Zero);
        Pump(80);
    }

    // Real input path: posted mouse and key messages go through the message loop like a user's would.
    static bool MarkupTest()
    {
        Editor.Silent = true;
        Bitmap white = new Bitmap(300, 200);
        using (Graphics g = Graphics.FromImage(white)) g.Clear(Color.White);
        Toast.Show(white, "300 × 200", true);
        Pump(50);
        Click(Toast.Current.Handle, new Point(20, 20));
        Editor e = Editor.Current;
        bool opened = e != null && Toast.Current == null;
        if (!opened) { Console.WriteLine("markup FAIL toast click did not open the editor"); return false; }
        IntPtr h = e.Handle;
        Point o = e.View.Location;
        DragOn(h, new Point(o.X + 10, o.Y + 10), new Point(o.X + 60, o.Y + 60)); // box, then undo it with the button
        Rectangle undo = e.Buttons[3];
        Click(h, new Point(undo.X + 5, undo.Y + 5));
        DragOn(h, new Point(o.X + 50, o.Y + 50), new Point(o.X + 150, o.Y + 120)); // box
        Key(h, Keys.D2); // arrow
        DragOn(h, new Point(o.X + 200, o.Y + 150), new Point(o.X + 260, o.Y + 180));
        // Ctrl+C: hold Ctrl in this thread's key state only (the real keyboard is untouched).
        byte[] ks = new byte[256];
        N.GetKeyboardState(ks);
        ks[(int)Keys.ControlKey] = 0x80;
        N.SetKeyboardState(ks);
        Key(h, Keys.C);
        ks[(int)Keys.ControlKey] = 0;
        N.SetKeyboardState(ks);
        Pump(300);
        Bitmap got = Clipboard.GetImage() as Bitmap;
        bool ok = got != null && got.Size == new Size(300, 200) && e.IsDisposed;
        Func<int, int, bool> red = (x, y) => { Color c = got.GetPixel(x, y); return c.R > 200 && c.G < 100 && c.B < 100; };
        if (ok) ok = red(50, 85) && red(150, 85) && !red(100, 85) && red(230, 165) && !red(20, 20) && !red(35, 35);
        Console.WriteLine("markup " + (ok ? "OK" : "FAIL " + (got == null ? "no image" : got.Size.ToString())));
        Toast.CloseNow();
        return ok;
    }

    // README image drawn off screen: selection + toast, or with --drawer the clipboard drawer.
    static void Shot(string outPath, string backdrop, bool drawer, bool markup)
    {
        Size sz = backdrop == null ? new Size(900, 600) : Image.FromFile(backdrop).Size;
        Rectangle all = new Rectangle(Point.Empty, sz);
        if (markup)
        {
            Rectangle part = new Rectangle(sz.Width * 6 / 100, sz.Height * 24 / 100, sz.Width * 60 / 100, sz.Height * 26 / 100);
            using (Bitmap full = Backdrop(sz.Width, sz.Height, backdrop))
            using (Bitmap crop = full.Clone(part, PixelFormat.Format32bppArgb))
            using (Editor ed = new Editor(crop))
            {
                float w = part.Width, h = part.Height;
                ed.Add(Editor.Tool.Box, new PointF(w * 0.07f, h * 0.36f), new PointF(w * 0.52f, h * 0.56f));
                ed.Add(Editor.Tool.Arrow, new PointF(w * 0.86f, h * 0.9f), new PointF(w * 0.56f, h * 0.52f));
                using (Bitmap outB = new Bitmap(ed.Width, ed.Height))
                {
                    using (Graphics g = Graphics.FromImage(outB)) ed.Draw(g);
                    outB.Save(outPath, ImageFormat.Png);
                }
            }
            return;
        }
        Overlay o = new Overlay(Backdrop(sz.Width, sz.Height, backdrop), all, all, all);
        o.Sel = new Rectangle(sz.Width * 18 / 100, sz.Height * 22 / 100, sz.Width * 56 / 100, sz.Height * 34 / 100);
        if (drawer)
        {
            using (Bitmap full = Backdrop(sz.Width, sz.Height, backdrop))
            {
                Clip[] demo = {
                    new Clip { Text = "Meeting moved to 15:30, same room" },
                    new Clip { Image = full.Clone(new Rectangle(0, 0, sz.Width, sz.Height / 3), PixelFormat.Format32bppArgb) },
                    new Clip { Text = "https://github.com/nihat3371/snip" },
                    new Clip { Text = "def greet(name, n=3):\n    return f\"Hello {name}! \" * n" },
                    new Clip { Image = full.Clone(o.Sel, PixelFormat.Format32bppArgb) },
                };
                int[] mins = { 0, 2, 9, 25, 70 };
                for (int i = demo.Length - 1; i >= 0; i--) { demo[i].At = DateTime.Now.AddMinutes(-mins[i]); History.Add(demo[i]); }
            }
            o.Sel = Rectangle.Empty;
            o.Anim = 1;
        }
        using (Bitmap outB = new Bitmap(sz.Width, sz.Height, PixelFormat.Format32bppArgb))
        {
            using (Graphics g = Graphics.FromImage(outB))
            {
                o.Draw(g, all);
                if (drawer) { outB.Save(outPath, ImageFormat.Png); return; }
                using (Bitmap crop = Backdrop(sz.Width, sz.Height, backdrop).Clone(o.Sel, PixelFormat.Format32bppArgb))
                using (Bitmap t = Toast.Render(crop, crop.Width + " × " + crop.Height, Ui.T("Click to mark up", "Tıkla, işaretle")))
                {
                    g.CompositingMode = CompositingMode.SourceOver;
                    g.DrawImage(t, new Rectangle((sz.Width - t.Width) / 2, sz.Height - t.Height - Ui.Px(28), t.Width, t.Height));
                }
            }
            outB.Save(outPath, ImageFormat.Png);
        }
    }
}
