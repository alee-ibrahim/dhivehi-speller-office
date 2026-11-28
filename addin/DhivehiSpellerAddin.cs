// Dhivehi Speller companion add-in for Word (COM add-in, .NET Framework 4.8, C# 5).
//
// Word only spell-checks text that is tagged with a proofing language and not
// marked "Do not check spelling". Documents often carry Thaana text marked
// that way (or with spelling errors hidden), so the speller never sees it.
// On every document Word opens or creates, this add-in:
//   - finds Thaana text (U+0780-U+07BF) marked "Do not check spelling" and
//     clears the mark, tagging that text Divehi (LCID 1125); nothing else is touched;
//   - turns "Hide spelling errors in this document" back off.
// The document's saved state is kept: if it had no unsaved changes before,
// Word still considers it unchanged afterwards (the fix lives in memory
// unless the user saves). Revisions are never created (Track Changes is
// paused while fixing and restored). Read-only, protected and Protected View
// documents are skipped. Every error is swallowed: Word must never notice.
//
// Built with the in-box compiler (see build.ps1); no Office PIAs: late binding
// plus the Word ApplicationEvents4 dispinterface declared below.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;

[assembly: System.Reflection.AssemblyTitle("Dhivehi Speller add-in for Word")]
[assembly: System.Reflection.AssemblyVersion("1.0.0.0")]

namespace DhivehiSpeller
{
    public enum ext_ConnectMode { ext_cm_AfterStartup = 0, ext_cm_Startup = 1, ext_cm_External = 2, ext_cm_CommandLine = 3 }
    public enum ext_DisconnectMode { ext_dm_HostShutdown = 0, ext_dm_UserClosed = 1 }

    /// IDTExtensibility2 (AddInDesignerObjects), declared here so no PIA is needed.
    /// Dual: Office calls it through the vtable, so the marshaling must match
    /// exactly (custom is a SAFEARRAY of VARIANT, not the default _Array).
    [ComImport, Guid("B65AD801-ABAF-11D0-BB8B-00A0C90F2744"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    public interface IDTExtensibility2
    {
        [DispId(1)] void OnConnection([In, MarshalAs(UnmanagedType.IDispatch)] object Application, [In] ext_ConnectMode ConnectMode, [In, MarshalAs(UnmanagedType.IDispatch)] object AddInInst, [In, MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] ref Array custom);
        [DispId(2)] void OnDisconnection([In] ext_DisconnectMode RemoveMode, [In, MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] ref Array custom);
        [DispId(3)] void OnAddInsUpdate([In, MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] ref Array custom);
        [DispId(4)] void OnStartupComplete([In, MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] ref Array custom);
        [DispId(5)] void OnBeginShutdown([In, MarshalAs(UnmanagedType.SafeArray, SafeArraySubType = VarEnum.VT_VARIANT)] ref Array custom);
    }

    /// Word ApplicationEvents4 (only the events used; Word skips the rest).
    [ComVisible(true), Guid("00020A01-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    public interface IWordAppEvents
    {
        [DispId(3)] void DocumentChange();
        [DispId(4)] void DocumentOpen([MarshalAs(UnmanagedType.IDispatch)] object Doc);
        [DispId(6)] void DocumentBeforeClose([MarshalAs(UnmanagedType.IDispatch)] object Doc, ref bool Cancel);
        [DispId(9)] void NewDocument([MarshalAs(UnmanagedType.IDispatch)] object Doc);
    }

    /// Reachable from VBA/PowerShell as COMAddIns("DhivehiSpeller.Connect").Object.
    [ComVisible(true), Guid("0B4B4E62-3A3C-4F0B-9C55-6C2B2E8E6D11"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    public interface IDhivehiSpellerAddin
    {
        /// Run the fix on one document now (even if it was already handled); returns the ranges re-enabled.
        [DispId(1)] int FixDocument([MarshalAs(UnmanagedType.IDispatch)] object Doc);
    }

    [ComVisible(true), Guid("5870369D-956F-4F74-AE69-41A1EA61F28A"), ProgId("DhivehiSpeller.Connect"), ClassInterface(ClassInterfaceType.None), ComDefaultInterface(typeof(IDhivehiSpellerAddin))]
    public class Connect : IDTExtensibility2, IWordAppEvents, IDhivehiSpellerAddin
    {
        const int Divehi = 1125;
        const int wdNoProtection = -1;
        const int MaxMatches = 20000;

        dynamic app;
        IConnectionPoint cp;
        int cookie;
        bool advised;
        readonly HashSet<string> done = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

        public void OnConnection(object Application, ext_ConnectMode ConnectMode, object AddInInst, ref Array custom)
        {
            try
            {
                app = Application;
                var cpc = (IConnectionPointContainer)Application;
                Guid iid = typeof(IWordAppEvents).GUID;
                cpc.FindConnectionPoint(ref iid, out cp);
                cp.Advise(this, out cookie);
                advised = true;
                try { ((dynamic)AddInInst).Object = this; } catch { }
                Log("connected");
            }
            catch (Exception e) { Log("connect failed: " + e.Message); }
        }

        public void OnStartupComplete(ref Array custom)
        {
            // Documents opened before the add-in connected (double-click start).
            try { foreach (dynamic d in app.Documents) Fix(d, "startup"); } catch (Exception e) { Log("startup: " + e.Message); }
        }

        public void OnDisconnection(ext_DisconnectMode RemoveMode, ref Array custom)
        {
            try { if (advised) cp.Unadvise(cookie); } catch { }
            advised = false;
            cp = null;
            app = null;
            done.Clear();
        }

        public void OnAddInsUpdate(ref Array custom) { }
        public void OnBeginShutdown(ref Array custom) { }

        public void DocumentOpen(object Doc) { Fix(Doc, "open"); }
        public void NewDocument(object Doc) { Fix(Doc, "new"); }
        public void DocumentBeforeClose(object Doc, ref bool Cancel)
        {
            try { done.Remove((string)((dynamic)Doc).FullName); } catch { }
        }
        public void DocumentChange()
        {
            try { if (app.Documents.Count > 0) Fix(app.ActiveDocument, "change"); } catch { }
        }

        /// Make Thaana text checkable in one document. Never throws.
        public int FixDocument(object Doc) { return Fix(Doc, "manual", true); }

        int Fix(object docObj, string why) { return Fix(docObj, why, false); }

        int Fix(object docObj, string why, bool force)
        {
            if (docObj == null) return 0;
            dynamic doc = docObj;
            string name = "?";
            try
            {
                name = doc.FullName;
                // Once per document object (DocumentChange fires on every switch).
                if (!done.Add(name) && !force) return 0;
                if (doc.ReadOnly || doc.ProtectionType != wdNoProtection) { Log(why + " skip (read-only/protected): " + name); return 0; }
            }
            catch (Exception e) { Log(why + " skip: " + e.Message); return 0; }

            var sw = Stopwatch.StartNew();
            bool saved = true, track = false, trackKnown = false;
            int fixedRanges = 0;
            bool shown = false;
            dynamic undo = null;
            bool screen = false;
            try
            {
                saved = doc.Saved;
                track = doc.TrackRevisions; trackKnown = true;
                if (track) doc.TrackRevisions = false;
                try { undo = app.UndoRecord; undo.StartCustomRecord("Dhivehi proofing"); } catch { undo = null; }
                try { screen = app.ScreenUpdating; if (screen) app.ScreenUpdating = false; } catch { screen = false; }

                if (!doc.ShowSpellingErrors) { doc.ShowSpellingErrors = true; shown = true; }

                // Every story: main text, headers/footers, text boxes, footnotes …
                foreach (dynamic story in doc.StoryRanges)
                {
                    dynamic s = story;
                    while (s != null)
                    {
                        fixedRanges += FixStory(s);
                        try { s = s.NextStoryRange; } catch { s = null; }
                    }
                }
            }
            catch (Exception e) { Log(why + " error: " + e.Message + " in " + name); }
            finally
            {
                try { if (undo != null) undo.EndCustomRecord(); } catch { }
                try { if (screen) app.ScreenUpdating = true; } catch { }
                try { if (trackKnown && track) doc.TrackRevisions = true; } catch { }
                try { if (saved && (fixedRanges > 0 || shown)) doc.Saved = true; } catch { }
            }
            Log(string.Format("{0} {1}: {2} Thaana range(s) re-enabled, show-errors fixed={3}, {4} ms", why, name, fixedRanges, shown, sw.ElapsedMilliseconds));
            return fixedRanges;
        }

        const int wdTrue = -1, wdUndefined = 9999999;

        /// Clear "Do not check spelling" on the Thaana text of one story. A story
        /// with nothing marked costs one property read; a fully marked one is
        /// fixed in one step (plus one per Latin stretch put back); otherwise
        /// only the marked paragraphs are touched.
        int FixStory(dynamic story)
        {
            int np = story.NoProofing;
            if (np == 0) return 0;
            if (np == wdTrue) return FixRange(story, true);
            // Partly marked: enable the whole story in one step, then put the mark
            // back on the foreign-letter stretches that had it. Cheap when foreign
            // text is sparse (the usual Dhivehi document); otherwise per paragraph.
            string text = story.Text ?? "";
            if (!HasThaana(text)) return 0;
            int s0 = story.Start;
            if (text.Length == (int)story.End - s0)
            {
                List<int[]> stretches = Stretches(text);
                if (stretches.Count <= 2000)
                {
                    var marked = new List<int[]>();
                    foreach (int[] st in stretches)
                    {
                        dynamic sub = story.Duplicate;
                        sub.SetRange(s0 + st[0], s0 + st[1]);
                        int snp = sub.NoProofing;
                        if (snp != 0) marked.Add(st);
                    }
                    if (!Enable(story)) return 0;
                    foreach (int[] st in marked)
                    {
                        dynamic sub = story.Duplicate;
                        sub.SetRange(s0 + st[0], s0 + st[1]);
                        try { sub.NoProofing = true; } catch { }
                    }
                    return 1;
                }
            }
            int n = 0, guard = 0;
            foreach (dynamic para in story.Paragraphs)
            {
                if (guard++ > MaxMatches) break;
                dynamic pr = para.Range;
                int pnp = pr.NoProofing;
                if (pnp != 0) n += FixRange(pr, pnp == wdTrue);
            }
            return n;
        }

        /// One range that has some "Do not check spelling" text. Only Thaana
        /// (and the punctuation, digits and spaces between Thaana words) is
        /// re-enabled; Latin text keeps its setting.
        int FixRange(dynamic r, bool allMarked)
        {
            string text = r.Text ?? "";
            if (!HasThaana(text)) return 0;
            if (!HasLatin(text)) return Enable(r) ? 1 : 0;
            int start = r.Start;
            if (text.Length != (int)r.End - start) return 0; // fields or hidden text: offsets unreliable, leave it
            int n = 0;
            if (allMarked)
            {
                // Enable everything, then put the mark back on each Latin stretch.
                if (!Enable(r)) return 0;
                n++;
                int i = 0;
                while (i < text.Length)
                {
                    if (!IsLatin(text[i])) { i++; continue; }
                    int a = i;
                    while (i < text.Length && !IsThaana(text[i]) && text[i] != '\r') i++;
                    dynamic sub = r.Duplicate;
                    sub.SetRange(start + a, start + i);
                    try { sub.NoProofing = true; } catch { }
                }
                return n;
            }
            // Partly marked: enable each stretch that has Thaana and no Latin.
            int k = 0;
            while (k < text.Length)
            {
                if (!IsThaana(text[k])) { k++; continue; }
                int a = k, last = k;
                while (k < text.Length && !IsLatin(text[k]) && text[k] != '\r') { if (IsThaana(text[k])) last = k; k++; }
                dynamic sub = r.Duplicate;
                sub.SetRange(start + a, start + last + 1);
                if (Enable(sub)) n++;
            }
            return n;
        }

        /// Maximal stretches [start, end) of non-Thaana text, not crossing a
        /// paragraph mark, that contain a foreign (non-Thaana) letter.
        static List<int[]> Stretches(string text)
        {
            var list = new List<int[]>();
            int i = 0;
            while (i < text.Length)
            {
                if (IsThaana(text[i]) || text[i] == '\r') { i++; continue; }
                int a = i;
                bool letter = false;
                while (i < text.Length && !IsThaana(text[i]) && text[i] != '\r') { if (IsForeign(text[i])) letter = true; i++; }
                if (letter) list.Add(new[] { a, i });
            }
            return list;
        }
        static bool IsForeign(char c) { return char.IsLetter(c) && !IsThaana(c); }

        static bool Enable(dynamic r)
        {
            try
            {
                r.NoProofing = false;
                r.LanguageIDOther = Divehi;
                return true;
            }
            catch { return false; }
        }
        static bool IsThaana(char c) { return c >= 'ހ' && c <= '޿'; }
        static bool HasThaana(string t) { foreach (char c in t) if (IsThaana(c)) return true; return false; }
        static bool IsLatin(char c) { return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z'); }
        static bool HasLatin(string t) { foreach (char c in t) if (IsLatin(c)) return true; return false; }

        static readonly string LogPath = InitLog();
        static string InitLog()
        {
            try
            {
                string dir = Path.GetDirectoryName(typeof(Connect).Assembly.Location);
                string spec = Path.Combine(dir, "trace.on");
                if (!File.Exists(spec)) return null;
                string target = File.ReadAllText(spec).Trim();
                if (target.Length == 0) target = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "DhivehiSpeller");
                Directory.CreateDirectory(target);
                return Path.Combine(target, "addin.log");
            }
            catch { return null; }
        }
        static void Log(string m)
        {
            if (LogPath == null) return;
            try { File.AppendAllText(LogPath, DateTime.Now.ToString("HH:mm:ss.fff") + " " + m + Environment.NewLine); } catch { }
        }
    }
}
