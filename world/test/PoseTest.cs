using System.Diagnostics;
using System.Globalization;
using System.Linq;
using UdonSharp;
using UdonSharp.Compiler;
using UdonSharpEditor;
using UnityEditor;
using UnityEditor.SceneManagement;
using UnityEngine;
using VRC.SDK3.Components;
using VRC.SDK3.Rendering;
using VRC.SDKBase;
using Debug = UnityEngine.Debug;

[InitializeOnLoad]
static class PoseTest
{
    const string Key = "posetest";
    static int step; static double next;

    static PoseTest() { EditorApplication.update += Tick; }

    public static void Run()
    {
        var script = AssetDatabase.LoadAssetAtPath<MonoScript>("Assets/Test/WorldBugsPose.cs");
        AssetDatabase.DeleteAsset("Assets/Test/WorldBugsPose.asset"); var program = ScriptableObject.CreateInstance<UdonSharpProgramAsset>();
        program.sourceCsScript = script; program.ScriptVersion = UdonSharpProgramVersion.CurrentVersion;
        AssetDatabase.CreateAsset(program, "Assets/Test/WorldBugsPose.asset");
        AssetDatabase.SaveAssets();
        UdonSharpCompilerV1.CompileSync();
        if (UdonSharpProgramAsset.AnyUdonSharpScriptHasError()) { Debug.Log("[Check] COMPILE ERRORS"); EditorApplication.Exit(2); return; }
        Debug.Log("[Check] compiled");
        EditorSceneManager.NewScene(NewSceneSetup.DefaultGameObjects);
        var floor = GameObject.CreatePrimitive(PrimitiveType.Plane); floor.transform.localScale = Vector3.one * 50;
        var world = new GameObject("VRCWorld"); var d = world.AddComponent<VRCSceneDescriptor>(); d.spawns = new[] { world.transform };
        world.AddComponent<VRC.Core.PipelineManager>();
        var go = new GameObject("WorldBugs"); var u = UdonSharpComponentExtensions.AddUdonSharpComponent<WorldBugsPose>(go);
        u.worldVersion = "2026-12-30 test"; UdonSharpEditorUtility.CopyProxyToUdon(u);
        EditorSceneManager.SaveScene(EditorSceneManager.GetActiveScene(), "Assets/Test/Test.unity");
        SessionState.SetBool(Key, true);
        EditorApplication.EnterPlaymode();
    }

    static void FakePhoto()
    {
        var flags = System.Reflection.BindingFlags.Static | System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.NonPublic;
        Debug.Log("[Check] members " + string.Join(" | ", typeof(VRCCameraSettings).GetMembers(flags).Where(m => m.Name.Contains("Photo") || m.Name.Contains("Ref") || m.Name.Contains("Mode") || m.Name.Contains("Active") || m.MemberType == System.Reflection.MemberTypes.Constructor).Select(m => m.ToString())));
        var cam = new GameObject("PhotoCam").AddComponent<Camera>(); cam.transform.SetPositionAndRotation(new Vector3(1.5f, 2.25f, -3.125f), Quaternion.Euler(12.5f, 271f, 15f)); cam.fieldOfView = 33.3f;
        var set = typeof(VRCCameraSettings).GetProperty("PhotoCameraRef", flags);
        if (set != null) set.SetValue(null, cam); else typeof(VRCCameraSettings).GetField("PhotoCameraRef", flags)?.SetValue(null, cam);
        var photo = VRCCameraSettings.PhotoCamera; Debug.Log("[Check] photo " + (photo == null ? "null" : photo.Active + " " + photo.Position));
        if (photo == null) return;
        System.Func<VRCCameraMode> mode = () => VRCCameraMode.PhotoOrVideo;
        var f = typeof(VRCCameraSettings).GetField("GetCameraMode", flags); if (f != null) f.SetValue(photo, mode); else typeof(VRCCameraSettings).GetProperty("GetCameraMode", flags)?.SetValue(photo, mode);
        UdonSharpEditorUtility.GetBackingUdonBehaviour(Object.FindObjectOfType<WorldBugsPose>()).SetProgramVariable("_photo", photo);
    }

    static void Tick()
    {
        if (!SessionState.GetBool(Key, false) || !EditorApplication.isPlaying) return;
        double now = EditorApplication.timeSinceStartup;
        if (next == 0) { next = now + 6; Application.SetStackTraceLogType(LogType.Log, StackTraceLogType.None); CultureInfo.CurrentCulture = new CultureInfo("uk-UA"); return; }
        if (now < next) return;
        next = now + 1.5; step++;
        var p = Networking.LocalPlayer; var cam = VRCCameraSettings.ScreenCamera;
        if (step <= 5)
        {
            Debug.Log($"[Check] {step} culture {CultureInfo.CurrentCulture.Name} 1.5={1.5f} cam {cam.Position.ToString("F3")} euler {cam.Rotation.eulerAngles.ToString("F2")} fov {cam.FieldOfView} {cam.PixelWidth}x{cam.PixelHeight} body {p.GetPosition().ToString("F3")} photo {(VRCCameraSettings.PhotoCamera == null ? "null" : "set")}");
            if (step == 3) FakePhoto();
            p.TeleportTo(new Vector3(-12.345f * step, 0.02f, 7.5f + step), Quaternion.Euler(0, 75f * step, 0));
            return;
        }
        var ub = UdonSharpEditorUtility.GetBackingUdonBehaviour(Object.FindObjectOfType<WorldBugsPose>());
        ub.SetProgramVariable("heartbeat", 1000f);
        double Time(int n) { var w = Stopwatch.StartNew(); for (int i = 0; i < n; i++) ub.SendCustomEvent("_Look"); return w.Elapsed.TotalMilliseconds / n; }
        Time(20);
        double still = Time(300);
        ub.SetProgramVariable("heartbeat", 0f);
        Time(20);
        double writing = Time(300);
        Debug.Log($"[Check] ms per look: still {still.ToString("F4", CultureInfo.InvariantCulture)}, writing {writing.ToString("F4", CultureInfo.InvariantCulture)}");
        SessionState.SetBool(Key, false);
        EditorApplication.Exit(0);
    }
}
