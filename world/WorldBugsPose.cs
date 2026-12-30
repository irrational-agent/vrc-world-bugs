using UdonSharp;
using UnityEngine;
using VRC.SDK3.Rendering;
using VRC.SDKBase;
using VRC.Udon.Common.Enums;

/// Writes where the visitor stands and looks into VRChat's log on their own PC. The World Bugs program reads these
/// lines there and finds out from which place a screenshot was taken. Nothing is sent over the network.
///
/// A line is written only when the view has changed, at most once per `interval`, and once per `heartbeat` while the
/// visitor stands still. Lengths are whole millimetres and angles are hundredths of a degree: whole numbers look the
/// same in every system language, while "1.5" becomes "1,5" on a Ukrainian PC. The format is described in
/// docs/log-format.md of the World Bugs project.
[UdonBehaviourSyncMode(BehaviourSyncMode.None)]
public class WorldBugsPose : UdonSharpBehaviour
{
    [Tooltip("Goes into every report, so that it is clear which upload the bug was seen in. Set it before each upload.")]
    public string worldVersion = "";
    [Tooltip("Seconds between looks at the camera.")]
    public float interval = 0.25f;
    [Tooltip("Seconds between lines while the visitor stands still.")]
    public float heartbeat = 10f;

#if !UNITY_ANDROID && !UNITY_IOS
    private const float MoveStep = 0.01f;   // metres
    private const float TurnStep = 0.3f;    // degrees
    private const long UnixEpochTicks = 621355968000000000L;

    private VRCPlayerApi _player;
    private VRCCameraSettings _screen;
    private VRCCameraSettings _photo;

    // what the last line said
    private float _writtenAt = -1000f;
    private Vector3 _position;
    private Quaternion _rotation = Quaternion.identity;
    private float _fov;
    private bool _photoOn;
    private Vector3 _photoPosition;
    private Quaternion _photoRotation = Quaternion.identity;
    private float _photoFov;

    private void Start()
    {
        _player = Networking.LocalPlayer;
        _screen = VRCCameraSettings.ScreenCamera;
        _photo = VRCCameraSettings.PhotoCamera;
        if (!Utilities.IsValid(_player) || _screen == null) return;
        Debug.Log(string.Format("[WorldBugs] 1 hello i={0} h={1} vr={2} w={3}",
            Mathf.RoundToInt(interval * 1000f), Mathf.RoundToInt(heartbeat * 1000f), _player.IsUserInVR() ? 1 : 0,
            worldVersion));
        _Look();
    }

    /// Underscore prefix: Udon refuses this event from the network.
    public void _Look()
    {
        if (!Utilities.IsValid(_player)) return;   // the visitor is leaving
        SendCustomEventDelayedSeconds(nameof(_Look), interval, EventTiming.LateUpdate);

        Vector3 position = _screen.Position;
        Quaternion rotation = _screen.Rotation;
        float fov = _screen.FieldOfView;
        bool photoOn = _photo != null && _photo.Active;

        bool changed = photoOn != _photoOn
            || Vector3.Distance(position, _position) > MoveStep
            || Quaternion.Angle(rotation, _rotation) > TurnStep
            || Mathf.Abs(fov - _fov) > TurnStep;
        if (photoOn && !changed)
        {
            changed = Vector3.Distance(_photo.Position, _photoPosition) > MoveStep
                || Quaternion.Angle(_photo.Rotation, _photoRotation) > TurnStep
                || Mathf.Abs(_photo.FieldOfView - _photoFov) > TurnStep;
        }
        if (!changed && Time.realtimeSinceStartup - _writtenAt < heartbeat) return;

        _writtenAt = Time.realtimeSinceStartup;
        _position = position;
        _rotation = rotation;
        _fov = fov;
        _photoOn = photoOn;

        long time = (System.DateTime.UtcNow.Ticks - UnixEpochTicks) / 10000L;
        string line = string.Format("[WorldBugs] 1 pose t={0} {1} b={2}", time,
            _View("", _screen, position, rotation, fov), _Millimetres(_player.GetPosition()));
        if (photoOn)
        {
            _photoPosition = _photo.Position;
            _photoRotation = _photo.Rotation;
            _photoFov = _photo.FieldOfView;
            line = string.Format("{0} {1} cm={2}", line,
                _View("c", _photo, _photoPosition, _photoRotation, _photoFov), _photo.CameraMode);
        }
        Debug.Log(line);
    }

    private string _View(string prefix, VRCCameraSettings camera, Vector3 position, Quaternion rotation, float fov)
    {
        Vector3 angles = rotation.eulerAngles;
        return string.Format("{0}p={1} {0}r={2},{3},{4} {0}f={5} {0}s={6}x{7}", prefix, _Millimetres(position),
            Mathf.RoundToInt(angles.x * 100f), Mathf.RoundToInt(angles.y * 100f), Mathf.RoundToInt(angles.z * 100f),
            Mathf.RoundToInt(fov * 100f), camera.PixelWidth, camera.PixelHeight);
    }

    private string _Millimetres(Vector3 v)
    {
        return string.Format("{0},{1},{2}", Mathf.RoundToInt(v.x * 1000f), Mathf.RoundToInt(v.y * 1000f),
            Mathf.RoundToInt(v.z * 1000f));
    }
#endif
}
